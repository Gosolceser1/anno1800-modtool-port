use super::*;

// ---------------------------------------------------------------------------
// Real retail trigger assets
// ---------------------------------------------------------------------------

fn find_retail_assets() -> Option<PathBuf> {
    let root = repo_root();
    [
        root.join("target/retail-live/data/config/export/main/asset/assets.xml"),
        root.join("target/retail-current/data33/data/config/export/main/asset/assets.xml"),
        root.join("target/retail-sample2/data/config/export/main/asset/assets.xml"),
    ]
    .into_iter()
    .find(|path| path.is_file())
}

fn leading_whitespace(line: &str) -> &str {
    let end = line.len() - line.trim_start().len();
    &line[..end]
}

/// Stream a retail `assets.xml` and collect every `<Asset>` whose direct
/// child is `<Template>Trigger</Template>`, preserving its original text.
fn extract_trigger_blocks(path: &Path) -> Vec<String> {
    let content = fs::read_to_string(path).expect("read retail assets.xml");
    let mut blocks = Vec::new();
    let mut pending: Option<(String, String)> = None;
    let mut collecting: Option<(String, Vec<String>)> = None;
    for line in content.lines() {
        let trimmed = line.trim();
        if let Some((indent, buffer)) = collecting.as_mut() {
            buffer.push(line.to_owned());
            if trimmed == "</Asset>" && leading_whitespace(line) == indent {
                let (_, buffer) = collecting.take().expect("collecting state");
                blocks.push(buffer.join("\n"));
            }
            continue;
        }
        if let Some((indent, first)) = pending.take() {
            if trimmed == "<Template>Trigger</Template>" {
                collecting = Some((indent, vec![first, line.to_owned()]));
                continue;
            }
            if trimmed == "<Asset>" {
                pending = Some((leading_whitespace(line).to_owned(), line.to_owned()));
                continue;
            }
        }
        if trimmed == "<Asset>" {
            pending = Some((leading_whitespace(line).to_owned(), line.to_owned()));
        }
    }
    blocks
}

#[test]
fn real_retail_trigger_assets_parse_and_import() {
    use modtool_features::triggers::TriggerCondition;

    let Some(path) = find_retail_assets() else {
        eprintln!("skipping retail trigger test: no retail assets.xml under target/");
        return;
    };
    let blocks = extract_trigger_blocks(&path);
    assert!(
        blocks.len() >= 100,
        "expected retail trigger assets in {}, found {}",
        path.display(),
        blocks.len()
    );

    let mut parsed: Vec<(String, modtool_features::triggers::TriggerAssetRecord)> = Vec::new();
    for block in &blocks {
        let document = Document::parse(block).expect("parse extracted trigger block");
        assert!(document.is_well_formed());
        let assets = collect_trigger_assets(&document);
        assert_eq!(assets.len(), 1, "each extracted block is one trigger asset");
        let asset = assets.into_iter().next().expect("asset");
        assert!(
            asset.guid.is_some(),
            "retail trigger without GUID: {:?}",
            asset.name
        );
        assert!(
            !asset.conditions.is_empty(),
            "retail trigger {:?} has no TriggerCondition",
            asset.guid
        );
        // Some retail triggers are marked UNUSED and carry no TriggerAction
        // (for example GUID 25060 in retail-live); conditions are still read.
        parsed.push((block.clone(), asset));
    }
    assert!(
        parsed.iter().any(|(_, asset)| !asset.actions.is_empty()),
        "expected at least one retail trigger action"
    );

    let count_kind = |predicate: &dyn Fn(&TriggerCondition) -> bool| -> usize {
        parsed
            .iter()
            .filter(|(_, asset)| {
                asset
                    .primary_condition()
                    .is_some_and(|condition| predicate(&condition.condition))
            })
            .count()
    };
    let always_true = count_kind(&|condition| matches!(condition, TriggerCondition::AlwaysTrue));
    let population =
        count_kind(&|condition| matches!(condition, TriggerCondition::PlayerCounter { .. }));
    let unlocked = count_kind(&|condition| matches!(condition, TriggerCondition::Unlocked { .. }));
    let events = count_kind(&|condition| matches!(condition, TriggerCondition::Event { .. }));
    assert!(always_true >= 1, "no always-true retail triggers found");
    assert!(population >= 1, "no population retail triggers found");
    eprintln!(
        "retail triggers in {}: {} total (always_true={}, population={}, unlocked={}, event={})",
        path.display(),
        parsed.len(),
        always_true,
        population,
        unlocked,
        events
    );

    let find = |guid: u32| -> Option<&(String, modtool_features::triggers::TriggerAssetRecord)> {
        parsed.iter().find(|(_, asset)| asset.guid == Some(g(guid)))
    };

    if let Some((_, asset)) = find(130_248) {
        assert_eq!(asset.name.as_deref(), Some("intermediate moderate 1.0"));
        assert!(asset.has_reset_trigger);
        assert!(asset.has_trigger_setup);
        let primary = asset.primary_condition().expect("condition");
        assert_eq!(
            primary.template, None,
            "retail 130248 uses auto-create without <Template>"
        );
        assert!(matches!(primary.condition, TriggerCondition::AlwaysTrue));
        assert_eq!(
            asset.unlock_assets(),
            vec![
                g(1_000_178),
                g(130_057),
                g(1_010_343),
                g(140_029),
                g(130_040),
                g(130_161)
            ]
        );
        assert_eq!(asset.unhide_assets(), vec![g(130_056)]);
        assert_eq!(
            asset.actions[0].template.as_deref(),
            Some("ActionUnlockAsset")
        );
        assert_eq!(
            asset.actions[0].unlock_groups,
            vec!["-1709803380".to_owned()]
        );
    }
    if let Some((_, asset)) = find(130_249) {
        let primary = asset.primary_condition().expect("condition");
        assert_eq!(primary.template.as_deref(), Some("ConditionPlayerCounter"));
        match &primary.condition {
            TriggerCondition::PlayerCounter {
                player_counter,
                context,
                counter_amount,
            } => {
                assert_eq!(player_counter.as_deref(), Some("PopulationByLevel"));
                assert_eq!(*context, Some(g(15_000_000)));
                assert_eq!(*counter_amount, Some(50));
            }
            other => panic!("unexpected condition for 130249: {other:?}"),
        }
        assert_eq!(asset.unlock_assets(), vec![g(130_056), g(130_162)]);
        assert_eq!(
            asset.unhide_assets(),
            vec![g(140_028), g(130_060), g(1_010_344)]
        );
    }
    if let Some((_, asset)) = find(111_799) {
        let primary = asset.primary_condition().expect("condition");
        assert_eq!(primary.template.as_deref(), Some("ConditionEvent"));
        match &primary.condition {
            TriggerCondition::Event {
                event,
                context_asset,
                event_count,
            } => {
                assert_eq!(event.as_deref(), Some("NewspaperMinIntervalEnded"));
                assert_eq!(*context_asset, None);
                assert_eq!(*event_count, None);
            }
            other => panic!("unexpected condition for 111799: {other:?}"),
        }
        assert!(
            asset
                .actions
                .iter()
                .any(|action| action.template.as_deref() == Some("ActionExecuteActionByChance"))
        );
    }
    if let Some((_, asset)) = find(141_003) {
        let primary = asset.primary_condition().expect("condition");
        assert_eq!(primary.template.as_deref(), Some("ConditionUnlocked"));
        assert!(matches!(
            primary.condition,
            TriggerCondition::Unlocked { unlock_needed: Some(guid) } if guid == g(1_010_520)
        ));
        assert_eq!(asset.unlock_assets(), vec![g(100_438), g(100_437)]);
        assert!(asset.unhide_assets().is_empty());
    } else {
        eprintln!("retail fixture does not contain trigger 141003; skipping that assertion block");
    }

    // Wrap real retail trigger assets as ModOps and feed them to
    // MODTRIGGERFROMFILE. 130248 exercises implicit-template inference;
    // 130249 / 141003 exercise population and unlock reading.
    let wrap = |block: &str| -> String {
        format!(
            "<ModOps>\n<ModOp Type=\"addNextSibling\" GUID='130248'>\n{block}\n</ModOp>\n</ModOps>\n"
        )
    };
    if let Some((block, _)) = find(130_248) {
        let read = read_trigger_state(&wrap(block)).expect("read real 130248 as trigger file");
        assert_eq!(read.template.as_deref(), Some("ConditionAlwaysTrue"));
        assert_eq!(read.explicit_template, None);
        let state = read.update.expect("update").into_state();
        assert_eq!(state.mode, TriggerMode::AlwaysTrue);
        assert_eq!(state.unlock_object, TriggerTarget::EMPTY);
    }
    if let Some((block, _)) = find(130_249) {
        let read = read_trigger_state(&wrap(block)).expect("read real 130249 as trigger file");
        assert_eq!(read.template.as_deref(), Some("ConditionPlayerCounter"));
        let state = read.update.expect("update").into_state();
        assert_eq!(state.mode, TriggerMode::Population);
        assert_eq!(state.unhide_population, target(Some(15_000_000), Some(50)));
        assert_eq!(state.unlock_population, TriggerTarget::EMPTY);
    }
    if let Some((block, _)) = find(141_003) {
        let read = read_trigger_state(&wrap(block)).expect("read real 141003 as trigger file");
        assert_eq!(read.template.as_deref(), Some("ConditionUnlocked"));
        let state = read.update.expect("update").into_state();
        assert_eq!(state.mode, TriggerMode::Unlock);
        assert_eq!(state.unhide_object, target(Some(1_010_520), None));
        // The canonical ConditionUnlocked path is what restored this target.
        assert_eq!(state.unlock_object, TriggerTarget::EMPTY);
    }
    if let Some((block, _)) = find(111_799) {
        let read = read_trigger_state(&wrap(block)).expect("read real 111799 as trigger file");
        assert_eq!(read.template.as_deref(), Some("ConditionEvent"));
        let state = read.update.expect("update").into_state();
        assert_eq!(state.mode, TriggerMode::Objects);
        assert_eq!(state.unhide_object, TriggerTarget::EMPTY);
        assert_eq!(state.unlock_object, TriggerTarget::EMPTY);
    }
}
