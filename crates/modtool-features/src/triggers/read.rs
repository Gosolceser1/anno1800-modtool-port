//! Reads triggers of the game and of mods (`MODTRIGGERFROMFILE`).

use super::*;

/// One `<TriggerCondition>` from a trigger asset or generated trigger.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerConditionRecord {
    /// Explicit `<Template>` text, `None` for an auto-create condition
    /// (`<IsBaseAutoCreateAsset>1</IsBaseAutoCreateAsset>`).
    pub template: Option<String>,
    /// Parsed condition kind and values.
    pub condition: TriggerCondition,
}

impl TriggerConditionRecord {
    /// Explicit template, or the canonical name inferred from the condition
    /// descriptor (or an explicit other template).
    pub fn effective_template(&self) -> Option<String> {
        if let Some(template) = &self.template
            && !template.is_empty()
        {
            return Some(template.clone());
        }
        match &self.condition {
            TriggerCondition::AlwaysTrue => Some("ConditionAlwaysTrue".to_owned()),
            TriggerCondition::Event { .. } => Some("ConditionEvent".to_owned()),
            TriggerCondition::Unlocked { .. } => Some("ConditionUnlocked".to_owned()),
            TriggerCondition::PlayerCounter { .. } => Some("ConditionPlayerCounter".to_owned()),
            TriggerCondition::Other { template } if !template.is_empty() => Some(template.clone()),
            TriggerCondition::Other { .. } => None,
        }
    }
}

/// Parsed trigger condition (`TriggerCondition/Values`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TriggerCondition {
    /// `ConditionAlwaysTrue` (empty descriptor, or `<ConditionAlwaysTrue/>`).
    AlwaysTrue,
    /// `ConditionEvent`; values may be absent for other event types (for
    /// example `NewspaperMinIntervalEnded`).
    Event {
        /// Inner `<ConditionEvent>` event name (e.g. `ObjectBuilt`).
        event: Option<String>,
        /// `ContextAsset` GUID.
        context_asset: Option<Guid>,
        /// `EventCount`.
        event_count: Option<u32>,
    },
    /// `ConditionUnlocked`; `UnlockNeeded` is the object that must be
    /// available.
    Unlocked {
        /// `UnlockNeeded` GUID.
        unlock_needed: Option<Guid>,
    },
    /// `ConditionPlayerCounter`; `Context` is a population GUID.
    PlayerCounter {
        /// `PlayerCounter` (e.g. `PopulationByLevel`).
        player_counter: Option<String>,
        /// `Context` population GUID.
        context: Option<Guid>,
        /// `CounterAmount`.
        counter_amount: Option<u32>,
    },
    /// Any other condition template (for example `ConditionIsDLCActive`).
    Other {
        /// Explicit template name, or empty when an auto-create condition had
        /// no recognized descriptor.
        template: String,
    },
}

/// One `<TriggerAction>` of a trigger asset.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerActionRecord {
    /// `<Template>` of the action.
    pub template: Option<String>,
    /// `ActionUnlockAsset/UnlockAssets/Item/Asset` GUIDs, in order.
    pub unlock_assets: Vec<Guid>,
    /// `ActionUnlockAsset/UnhideAssets/Item/Asset` GUIDs, in order.
    pub unhide_assets: Vec<Guid>,
    /// `ActionUnlockAsset/UnlockGroups/Item/Group` raw values (they may be
    /// signed 32-bit group IDs).
    pub unlock_groups: Vec<String>,
    /// `ActionRegisterTrigger/TriggerAsset` GUIDs, in order.
    pub register_trigger_assets: Vec<Guid>,
}

/// Parsed `<Asset><Template>Trigger</Template>…</Asset>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerAssetRecord {
    /// `Values/Standard/GUID`.
    pub guid: Option<Guid>,
    /// `Values/Standard/Name`.
    pub name: Option<String>,
    /// `Values/Standard/IconFilename`.
    pub icon_filename: Option<String>,
    /// All trigger conditions in document order.
    pub conditions: Vec<TriggerConditionRecord>,
    /// All trigger actions (`TriggerActions/Item/TriggerAction`) in order.
    pub actions: Vec<TriggerActionRecord>,
    /// `<Trigger><ResetTrigger>` is present (retail triggers usually have it;
    /// generated triggers do not).
    pub has_reset_trigger: bool,
    /// `<Values><TriggerSetup>` is present.
    pub has_trigger_setup: bool,
}

impl TriggerAssetRecord {
    /// First condition, if any (the one `MODTRIGGERFROMFILE` dispatches on and
    /// `IMPORTTRIGGERS` reads).
    pub fn primary_condition(&self) -> Option<&TriggerConditionRecord> {
        self.conditions.first()
    }

    /// All asset GUIDs unlocked by `ActionUnlockAsset` actions.
    pub fn unlock_assets(&self) -> Vec<Guid> {
        let mut assets = Vec::new();
        for action in &self.actions {
            assets.extend(action.unlock_assets.iter().copied());
        }
        assets
    }

    /// All asset GUIDs unhidden by `ActionUnlockAsset` actions.
    pub fn unhide_assets(&self) -> Vec<Guid> {
        let mut assets = Vec::new();
        for action in &self.actions {
            assets.extend(action.unhide_assets.iter().copied());
        }
        assets
    }
}

/// True for an `<Asset>` whose direct `<Template>` child is `Trigger`
/// (`//Asset[Template="Trigger"]`).
pub(super) fn is_trigger_asset_node(document: &Document, node: NodeId) -> bool {
    document.name(node) == Some("Asset")
        && document
            .child_text(node, "Template")
            .is_some_and(|template| template.trim() == TRIGGER_TEMPLATE)
}

/// Every element node of the document (including all top-level roots), in
/// document order.
pub(super) fn all_element_nodes(document: &Document) -> Vec<NodeId> {
    let mut nodes = Vec::new();
    for root in document.root_elements() {
        if document.name(root).is_some() {
            nodes.push(root);
        }
        nodes.extend(
            document
                .descendants(root)
                .filter(|&node| document.name(node).is_some()),
        );
    }
    nodes
}

/// Trimmed, non-empty text at a direct-child path.
pub(super) fn value_at_path(document: &Document, node: NodeId, path: &[&str]) -> Option<String> {
    let text = document.path_text(node, path)?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

/// Tolerant GUID parse at a path (invalid values become `None`).
pub(super) fn guid_text_at(document: &Document, node: NodeId, path: &[&str]) -> Option<Guid> {
    value_at_path(document, node, path).and_then(|text| parse_guid_text(&text))
}

/// Tolerant amount parse at a path (invalid values become `None`).
pub(super) fn u32_text_at(document: &Document, node: NodeId, path: &[&str]) -> Option<u32> {
    value_at_path(document, node, path).and_then(|text| parse_u32_text(&text))
}

pub(super) fn event_values(document: &Document, node: NodeId) -> TriggerCondition {
    TriggerCondition::Event {
        event: value_at_path(
            document,
            node,
            &["Values", "ConditionEvent", "ConditionEvent"],
        ),
        context_asset: guid_text_at(
            document,
            node,
            &["Values", "ConditionEvent", "ContextAsset"],
        ),
        event_count: u32_text_at(document, node, &["Values", "ConditionEvent", "EventCount"]),
    }
}

pub(super) fn player_counter_values(document: &Document, node: NodeId) -> TriggerCondition {
    TriggerCondition::PlayerCounter {
        player_counter: value_at_path(
            document,
            node,
            &["Values", "ConditionPlayerCounter", "PlayerCounter"],
        ),
        context: guid_text_at(
            document,
            node,
            &["Values", "ConditionPlayerCounter", "Context"],
        ),
        counter_amount: u32_text_at(
            document,
            node,
            &["Values", "ConditionPlayerCounter", "CounterAmount"],
        ),
    }
}

pub(super) fn unlocked_values(document: &Document, node: NodeId) -> TriggerCondition {
    TriggerCondition::Unlocked {
        unlock_needed: guid_text_at(
            document,
            node,
            &["Values", "ConditionUnlocked", "UnlockNeeded"],
        ),
    }
}

pub(super) fn infer_condition(document: &Document, node: NodeId) -> TriggerCondition {
    for descendant in document.descendants(node) {
        if document.name(descendant).is_none() {
            continue;
        }
        match document.name(descendant) {
            Some("ConditionAlwaysTrue") => return TriggerCondition::AlwaysTrue,
            Some("ConditionEvent") => return event_values(document, node),
            Some("ConditionUnlocked") => return unlocked_values(document, node),
            Some("ConditionPlayerCounter") => return player_counter_values(document, node),
            _ => {}
        }
    }
    TriggerCondition::Other {
        template: String::new(),
    }
}

/// Parse one `<TriggerCondition>` element.
pub(super) fn trigger_condition_record(
    document: &Document,
    node: NodeId,
) -> TriggerConditionRecord {
    let template = value_at_path(document, node, &["Template"]);
    let condition = match template.as_deref() {
        Some("ConditionAlwaysTrue") => TriggerCondition::AlwaysTrue,
        Some("ConditionEvent") => event_values(document, node),
        Some("ConditionUnlocked") => unlocked_values(document, node),
        Some("ConditionPlayerCounter") => player_counter_values(document, node),
        Some(other) => TriggerCondition::Other {
            template: other.to_owned(),
        },
        None => infer_condition(document, node),
    };
    TriggerConditionRecord {
        template,
        condition,
    }
}

/// Collect `Item/<value>` GUIDs under `container`.
pub(super) fn collect_item_guids(document: &Document, container: NodeId) -> Vec<Guid> {
    let mut guids = Vec::new();
    for item in document.children_named(container, "Item") {
        for value in document.children_named(item, "Asset") {
            if let Some(guid) = document
                .text_content(value)
                .and_then(|text| parse_guid_text(text.trim()))
            {
                guids.push(guid);
            }
        }
    }
    guids
}

/// Collect `Item/<value>` raw text values under `container`.
pub(super) fn collect_item_texts(
    document: &Document,
    container: NodeId,
    value_name: &str,
) -> Vec<String> {
    let mut values = Vec::new();
    for item in document.children_named(container, "Item") {
        for value in document.children_named(item, value_name) {
            if let Some(text) = document.text_content(value) {
                let text = text.trim();
                if !text.is_empty() {
                    values.push(text.to_owned());
                }
            }
        }
    }
    values
}

pub(super) fn read_trigger_action(document: &Document, action: NodeId) -> TriggerActionRecord {
    let template = value_at_path(document, action, &["Template"]);
    let values = document.child(action, "Values");
    let action_unlock = values.and_then(|values| document.child(values, "ActionUnlockAsset"));
    let mut unlock_assets = Vec::new();
    let mut unhide_assets = Vec::new();
    let mut unlock_groups = Vec::new();
    if let Some(action_unlock) = action_unlock {
        if let Some(container) = document.child(action_unlock, "UnlockAssets") {
            unlock_assets.extend(collect_item_guids(document, container));
        }
        if let Some(container) = document.child(action_unlock, "UnhideAssets") {
            unhide_assets.extend(collect_item_guids(document, container));
        }
        if let Some(container) = document.child(action_unlock, "UnlockGroups") {
            unlock_groups.extend(collect_item_texts(document, container, "Group"));
        }
    }
    let mut register_trigger_assets = Vec::new();
    if let Some(register) =
        values.and_then(|values| document.child(values, "ActionRegisterTrigger"))
    {
        for value in document.children_named(register, "TriggerAsset") {
            if let Some(guid) = document
                .text_content(value)
                .and_then(|text| parse_guid_text(text.trim()))
            {
                register_trigger_assets.push(guid);
            }
        }
    }
    TriggerActionRecord {
        template,
        unlock_assets,
        unhide_assets,
        unlock_groups,
        register_trigger_assets,
    }
}

/// Read a trigger asset from an `Asset` node. Tolerant: missing or
/// non-numeric values become `None`/are skipped; the caller decides whether a
/// value is required.
pub fn read_trigger_asset(document: &Document, asset_node: NodeId) -> TriggerAssetRecord {
    let guid = guid_text_at(document, asset_node, &["Values", "Standard", "GUID"]);
    let name = value_at_path(document, asset_node, &["Values", "Standard", "Name"]);
    let icon_filename = value_at_path(
        document,
        asset_node,
        &["Values", "Standard", "IconFilename"],
    );
    let mut conditions = Vec::new();
    let mut actions = Vec::new();
    let mut has_reset_trigger = false;
    if let Some(trigger) = document.find_path(asset_node, &["Values", "Trigger"]) {
        for node in document.descendants_named(trigger, "TriggerCondition") {
            conditions.push(trigger_condition_record(document, node));
        }
        has_reset_trigger = document.child(trigger, "ResetTrigger").is_some();
        if let Some(trigger_actions) = document.child(trigger, "TriggerActions") {
            for item in document.children_named(trigger_actions, "Item") {
                for action in document.children_named(item, "TriggerAction") {
                    actions.push(read_trigger_action(document, action));
                }
            }
        }
    }
    let has_trigger_setup = document
        .find_path(asset_node, &["Values", "TriggerSetup"])
        .is_some();
    TriggerAssetRecord {
        guid,
        name,
        icon_filename,
        conditions,
        actions,
        has_reset_trigger,
        has_trigger_setup,
    }
}

/// Collect every `<Asset><Template>Trigger</Template>…</Asset>` in document
/// order (used for real retail validation and trigger definition search).
pub fn collect_trigger_assets(document: &Document) -> Vec<TriggerAssetRecord> {
    all_element_nodes(document)
        .into_iter()
        .filter(|&node| is_trigger_asset_node(document, node))
        .map(|node| read_trigger_asset(document, node))
        .collect()
}

// ---------------------------------------------------------------------------
// MODTRIGGERFROMFILE
// ---------------------------------------------------------------------------

/// Result of `MODTRIGGERFROMFILE` (lines 44010–44071): the trigger template
/// that was recognized and the partial state update it defines.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerFileRead {
    /// Effective template of the first trigger condition (explicit, or
    /// inferred from the condition descriptor when `<Template>` is absent).
    pub template: Option<String>,
    /// Explicit `<Template>` text of the first trigger condition, if present.
    pub explicit_template: Option<String>,
    /// Partial state update; `None` when the file has no recognized trigger
    /// condition.
    pub update: Option<TriggerStateUpdate>,
    /// Number of `<TriggerCondition>` elements in the document.
    pub condition_count: usize,
    /// `Standard/GUID` of the first `Template=Trigger` asset, when present.
    pub trigger_guid: Option<Guid>,
    /// All `Template=Trigger` asset GUIDs in the document.
    pub trigger_guids: Vec<Guid>,
}

impl TriggerFileRead {
    /// Apply the parsed update onto an existing state (the legacy function
    /// only assigns fields that exist in the file).
    pub fn apply_to(&self, state: &mut TriggerState) {
        if let Some(update) = &self.update {
            update.apply_to(state);
        }
    }
}

pub(super) fn condition_nodes(document: &Document) -> Vec<NodeId> {
    all_element_nodes(document)
        .into_iter()
        .filter(|&node| document.name(node) == Some("TriggerCondition"))
        .collect()
}

pub(super) fn error_guid(field: &str, value: &str) -> TriggerError {
    TriggerError::InvalidValue {
        field: field.to_owned(),
        value: value.to_owned(),
    }
}

pub(super) fn error_amount(field: &str, value: &str) -> TriggerError {
    TriggerError::InvalidValue {
        field: field.to_owned(),
        value: value.to_owned(),
    }
}

pub(super) fn required_guid_at(
    document: &Document,
    node: NodeId,
    path: &[&str],
    field: &str,
) -> Result<Option<Guid>, TriggerError> {
    match value_at_path(document, node, path) {
        Some(text) => parse_guid_text(&text)
            .map(Some)
            .ok_or_else(|| error_guid(field, &text)),
        None => Ok(None),
    }
}

pub(super) fn required_amount_at(
    document: &Document,
    node: NodeId,
    path: &[&str],
    field: &str,
) -> Result<Option<u32>, TriggerError> {
    match value_at_path(document, node, path) {
        Some(text) => parse_u32_text(&text)
            .map(Some)
            .ok_or_else(|| error_amount(field, &text)),
        None => Ok(None),
    }
}

/// Event target of one condition: `ContextAsset` and `EventCount`.
pub(super) fn apply_event_target(
    document: &Document,
    node: NodeId,
    target: &mut TriggerTargetUpdate,
) -> Result<(), TriggerError> {
    target.guid = required_guid_at(
        document,
        node,
        &["Values", "ConditionEvent", "ContextAsset"],
        "ContextAsset",
    )?;
    target.amount = required_amount_at(
        document,
        node,
        &["Values", "ConditionEvent", "EventCount"],
        "EventCount",
    )?;
    Ok(())
}

/// Unlock target of one condition. The canonical `ConditionUnlocked` path is
/// authoritative (fixing the 5.5 `ConditionEvent` path bug); the legacy path
/// is accepted as a fallback for files written against the buggy reader.
pub(super) fn apply_unlocked_target(
    document: &Document,
    node: NodeId,
    target: &mut TriggerTargetUpdate,
) -> Result<(), TriggerError> {
    let value = value_at_path(
        document,
        node,
        &["Values", "ConditionUnlocked", "UnlockNeeded"],
    )
    .or_else(|| {
        value_at_path(
            document,
            node,
            &["Values", "ConditionEvent", "UnlockNeeded"],
        )
    });
    target.guid = match value {
        Some(text) => {
            Some(parse_guid_text(&text).ok_or_else(|| error_guid("UnlockNeeded", &text))?)
        }
        None => None,
    };
    Ok(())
}

/// Population target of one condition: `Context` and `CounterAmount`.
pub(super) fn apply_population_target(
    document: &Document,
    node: NodeId,
    target: &mut TriggerTargetUpdate,
) -> Result<(), TriggerError> {
    target.guid = required_guid_at(
        document,
        node,
        &["Values", "ConditionPlayerCounter", "Context"],
        "Context",
    )?;
    target.amount = required_amount_at(
        document,
        node,
        &["Values", "ConditionPlayerCounter", "CounterAmount"],
        "CounterAmount",
    )?;
    Ok(())
}

pub(super) fn read_trigger_state_document(
    document: &Document,
) -> Result<TriggerFileRead, TriggerError> {
    let nodes = condition_nodes(document);
    let records: Vec<TriggerConditionRecord> = nodes
        .iter()
        .map(|&node| trigger_condition_record(document, node))
        .collect();
    let assets = collect_trigger_assets(document);
    let trigger_guids: Vec<Guid> = assets.iter().filter_map(|asset| asset.guid).collect();
    let mut read = TriggerFileRead {
        template: None,
        explicit_template: None,
        update: None,
        condition_count: nodes.len(),
        trigger_guid: trigger_guids.first().copied(),
        trigger_guids,
    };
    let Some(first) = records.first() else {
        return Ok(read);
    };
    read.template = first.effective_template();
    read.explicit_template = first.template.clone();
    let second = nodes.get(1).copied();

    let update = match &first.condition {
        TriggerCondition::AlwaysTrue => Some(TriggerStateUpdate {
            mode: Some(TriggerMode::AlwaysTrue),
            ..TriggerStateUpdate::default()
        }),
        TriggerCondition::Event { .. } => {
            let mut update = TriggerStateUpdate {
                mode: Some(TriggerMode::Objects),
                ..TriggerStateUpdate::default()
            };
            apply_event_target(document, nodes[0], &mut update.unhide_object)?;
            if let Some(second) = second {
                apply_event_target(document, second, &mut update.unlock_object)?;
            }
            Some(update)
        }
        TriggerCondition::Unlocked { .. } => {
            let mut update = TriggerStateUpdate {
                mode: Some(TriggerMode::Unlock),
                ..TriggerStateUpdate::default()
            };
            apply_unlocked_target(document, nodes[0], &mut update.unhide_object)?;
            if let Some(second) = second {
                apply_unlocked_target(document, second, &mut update.unlock_object)?;
            }
            Some(update)
        }
        TriggerCondition::PlayerCounter { .. } => {
            let mut update = TriggerStateUpdate {
                mode: Some(TriggerMode::Population),
                ..TriggerStateUpdate::default()
            };
            apply_population_target(document, nodes[0], &mut update.unhide_population)?;
            if let Some(second) = second {
                apply_population_target(document, second, &mut update.unlock_population)?;
            }
            Some(update)
        }
        TriggerCondition::Other { .. } => None,
    };
    read.update = update;
    Ok(read)
}

/// `MODTRIGGERFROMFILE` (lines 44010–44071) reading a file. Encoding is
/// detected by the tolerant DOM (UTF-8, UTF-16, Windows-1252); MSXML-level
/// well-formedness is required, as in the legacy loader.
pub fn read_trigger_state_file(path: &Path) -> Result<TriggerFileRead, TriggerError> {
    let bytes = fs::read(path).map_err(|source| TriggerError::Read {
        path: path.to_path_buf(),
        source,
    })?;
    let source = path.display().to_string();
    let document = parse_well_formed_bytes(&bytes, &source)?;
    read_trigger_state_document(&document)
}
