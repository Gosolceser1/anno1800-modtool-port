//! Fixed lists of the original and the entries of the choice boxes.

use std::path::Path;

use crate::data::load_helpers::{effect_list_name, effect_lists_of};
use modtool_features::triggers::{PARTICIPANTS, Participant};

use super::model::BuildingKind;
use crate::data::guid_allocator::MOD_GUID_BASE;
use crate::data::texts::GameTexts;
use crate::editors::product::parse_list_file_name;
use crate::ui::form::{Lang, translate};

pub const REGION_NAMES: [&str; 4] = ["Moderate", "Colony01", "Arctic", "Africa"];

/// `$QMININGAREASID` / `$QMININGAREASTEXT` (39095-39096). Index 0 = none.
pub const WORK_AREAS: [(&str, &str); 16] = [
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
    ("1389", "DLC12Ore1"),
    ("1391", "DLC12Ore2"),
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

/// `$QMININGAREASTAGS`: Slot/SlotType for a work area index.
pub fn work_area_tag(index: usize) -> &'static str {
    const TAGS: [&str; 16] = [
        "",
        "Clay",
        "Coal",
        "Iron",
        "Tin",
        "Copper",
        "Cement",
        "GoldOre",
        "GoldOre",
        "River",
        "River",
        "River",
        "SAGas",
        "Bauxite",
        "DLC12Ore1",
        "DLC12Ore2",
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
    let Ok(contents) =
        modtool_core::autoit::read_text(editor_files.join("_lFertilityAll").join("xml.list"))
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
    let name = |participant: &Participant| match lang {
        Lang::German => participant.friendly_german,
        _ => participant.friendly,
    };
    PARTICIPANTS
        .iter()
        .map(|one| name(one).to_owned())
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

/// `GETEFFECTLISTS` 47450-47471: scan `_lEffects/*.xml` for the object GUID and
/// return `TEXTFORID(id)|id` rows. The recovered cache directory is empty, so
/// this is empty unless the user populates it.
pub fn effect_rows_for(
    editor_files: Option<&Path>,
    object_guid: &str,
    texts: &GameTexts,
    _lang: Lang,
) -> Vec<[String; 2]> {
    effect_lists_of(editor_files, object_guid)
        .into_iter()
        .map(|id| [effect_list_name(editor_files, &id, texts), id])
        .collect()
}

/// The ModOps document of `SAVEFARM` (54053) / `SAVEFACTORY7` (53456) around
/// the asset: an original building is replaced, an own one is added.
pub fn modops_wrapper(kind: BuildingKind, guid: &str, author: &str, asset_xml: &str) -> String {
    let note = match kind {
        BuildingKind::Farm => "",
        BuildingKind::Factory => "<!-- ModTool Factory -->\n",
    };
    let own = guid
        .parse::<u64>()
        .is_ok_and(|value| value >= MOD_GUID_BASE);
    let open = if own {
        format!(
            "<ModOp GUID='100451' Type=\"{}\">",
            modtool_core::modop_type::ADD_NEXT_SIBLING
        )
    } else {
        format!(
            "<ModOp GUID='{guid}' Type=\"{}\" Path=\"/\">",
            modtool_core::modop_type::REPLACE
        )
    };
    let author = author.replace("--", "-");
    format!(
        "<?xml version=\"1.0\"?>\n<!-- Author: {author} -->\n<ModOps>\n{note}{open}\n{asset_xml}\n</ModOp>\n</ModOps>\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "Effects lists" of the factory editor named a list `Â§--192423--Â§` (the owner's picture
    /// of 2027-01-01). The game has no English text for it; the list carries one itself.
    #[test]
    fn an_effect_list_without_a_text_of_the_game_has_its_own_name() {
        let home = tempfile::tempdir().unwrap();
        let folder = home.path().join("_lEffects");
        std::fs::create_dir_all(&folder).unwrap();
        let list = |guid: &str, name: &str, own: &str| {
            format!(
                "<ModOps>\r\n  <ModOp GUID=\"{guid}\" Type=\"Replace\" Path=\"/\">\r\n<Asset>\
                 <Template>ItemEffectTargetPool</Template><Values><Standard><GUID>{guid}</GUID>\
                 <Name>{name}</Name></Standard>{own}<ItemEffectTargetPool><EffectTargetGUIDs>\
                 <Item><GUID>1010324</GUID></Item></EffectTargetGUIDs></ItemEffectTargetPool>\
                 </Values></Asset></ModOp></ModOps>"
            )
        };
        let english = "<Text><LocaText><English><Text>All Buildings employing Engineers</Text>\
                       <Status>ToBeDeleted</Status></English></LocaText></Text>";
        for (file, contents) in [
            (
                "192423 [\u{c2}\u{a7}--192423--\u{c2}\u{a7}].xml",
                list("192423", "all engineer production", english),
            ),
            ("192424 [192424].xml", list("192424", "all of it", "")),
            ("192425 [Mills].xml", list("192425", "mills", english)),
        ] {
            std::fs::write(folder.join(file), contents).unwrap();
        }
        let texts = GameTexts::default();
        texts.insert("192425", "All Mills");
        let mut rows = effect_rows_for(Some(home.path()), "1010324", &texts, Lang::English);
        rows.sort();
        assert_eq!(
            rows,
            [
                ["All Buildings employing Engineers", "192423"],
                ["All Mills", "192425"],
                ["all of it", "192424"],
            ]
            .map(|row| row.map(str::to_owned))
        );
    }

    #[test]
    fn constants_match_the_original_arrays() {
        assert_eq!(participant_combo_items(Lang::English)[0], "Farmer");
        assert_eq!(participant_combo_items(Lang::German)[0], "Bauer");
        assert_eq!(WORK_AREAS[1], ("100418", "clay"));
        assert_eq!(WORK_AREAS[14], ("1389", "DLC12Ore1"));
        assert_eq!(WORK_AREAS[15], ("1391", "DLC12Ore2"));
        assert_eq!(work_area_tag(9), "River");
        assert_eq!(work_area_tag(14), "DLC12Ore1");
        assert_eq!(work_area_tag(15), "DLC12Ore2");
        assert_eq!(TERRAIN_OPTIONS[3].1, "Water_Including_Coast");
        assert_eq!(INCIDENT_FIELDS.len(), 19);
        assert_eq!(INCIDENT_FIELDS[17].var, "$IILLNESSHAPPINESSMIN");
    }
}
