//! Writes the triggers of an object (`OUTPUTTRIGGERS`, `MODCREATETRIGGER`,
//! `XML_OUTPUTTRIGGERRESET`).

use super::*;

/// Options shared by all `OUTPUTTRIGGER*` renderers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerOutputOptions {
    /// `GUID='…'` attribute of the emitted `<ModOp>` (legacy: `130248`).
    pub anchor_guid: Guid,
    /// `$G_PASSIVEGUID`: when `> 0`, a passive-trade-list item is prepended.
    pub passive_guid: Option<Guid>,
    /// `$CHAINGUID`: when `> 0`, a production-chain item is appended.
    pub chain_guid: Option<Guid>,
}

impl Default for TriggerOutputOptions {
    fn default() -> Self {
        Self {
            anchor_guid: TRIGGER_ANCHOR_GUID,
            passive_guid: None,
            chain_guid: None,
        }
    }
}

impl TriggerOutputOptions {
    /// Passive GUID as emitted: `Int($G_PASSIVEGUID) > 0`.
    fn passive(&self) -> Option<Guid> {
        self.passive_guid.filter(|guid| guid.value() > 0)
    }

    /// Chain GUID as emitted: `Int($CHAINGUID) > 0`.
    fn chain(&self) -> Option<Guid> {
        self.chain_guid.filter(|guid| guid.value() > 0)
    }
}

/// One trigger to render, before GUID allocation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TriggerFragment {
    /// `OUTPUTTRIGGERTRUE`: always-true trigger unlocking both sides.
    AlwaysTrue,
    /// `OUTPUTTRIGGEROBJECT`: `ConditionEvent` with `ObjectBuilt`.
    Object {
        /// Which action container (`UnhideAssets`/`UnlockAssets`) is emitted.
        role: TriggerRole,
        /// Object to build and amount; a missing/zero GUID falls back to
        /// [`TriggerFragment::AlwaysTrue`].
        target: TriggerTarget,
    },
    /// `OUTPUTTRIGGERUNLOCKED`: `ConditionUnlocked` / `UnlockNeeded`.
    Unlocked {
        /// Which action container is emitted.
        role: TriggerRole,
        /// Object that must be available; missing/zero falls back to true.
        target: TriggerTarget,
    },
    /// `OUTPUTTRIGGERPOPULATION`: `ConditionPlayerCounter`.
    Population {
        /// Which action container is emitted.
        role: TriggerRole,
        /// Population level; missing/zero falls back to true.
        target: TriggerTarget,
    },
}

impl TriggerFragment {
    /// Effective condition kind after the legacy missing-target fallback.
    pub fn output_kind(&self) -> TriggerOutputKind {
        match self {
            Self::AlwaysTrue => TriggerOutputKind::AlwaysTrue,
            Self::Object { target, .. } => {
                if target.effective_guid().is_some() {
                    TriggerOutputKind::Event
                } else {
                    TriggerOutputKind::AlwaysTrue
                }
            }
            Self::Unlocked { target, .. } => {
                if target.effective_guid().is_some() {
                    TriggerOutputKind::Unlocked
                } else {
                    TriggerOutputKind::AlwaysTrue
                }
            }
            Self::Population { target, .. } => {
                if target.effective_guid().is_some() {
                    TriggerOutputKind::Population
                } else {
                    TriggerOutputKind::AlwaysTrue
                }
            }
        }
    }

    /// Effective target after fallback; `None` for [`TriggerOutputKind::AlwaysTrue`].
    pub fn effective_target(&self) -> Option<TriggerTarget> {
        let target = match self {
            Self::AlwaysTrue => return None,
            Self::Object { target, .. }
            | Self::Unlocked { target, .. }
            | Self::Population { target, .. } => *target,
        };
        target.effective_guid().map(|_| target)
    }

    /// `true` when a missing/zero target caused the legacy `OUTPUTTRIGGERTRUE`
    /// fallback.
    pub fn is_fallback(&self) -> bool {
        !matches!(self, Self::AlwaysTrue) && self.output_kind() == TriggerOutputKind::AlwaysTrue
    }
}

/// `OUTPUTTRIGGERHEADER` (lines 54717–54729): the static trigger header with
/// the allocated trigger GUID. Returns the header text plus the GUID.
pub(super) fn header(trigger_guid: Guid) -> String {
    format!(
        "<Asset>\n<Template>Trigger</Template>\n<Values>\n<Standard>\n<GUID>{trigger_guid}</GUID>\n<Name>{TRIGGER_ASSET_NAME}</Name>\n</Standard>\n<Trigger>\n<TriggerCondition>\n"
    )
}

/// `OUTPUTTRIGGERFOOTER` (lines 54705–54716): closing tags emitted after the
/// action block of every trigger.
pub fn trigger_footer_xml() -> String {
    "</ActionUnlockAsset>\n</Values>\n</TriggerAction>\n</Item>\n</TriggerActions>\n</Trigger>\n<TriggerSetup/>\n</Values>\n</Asset>\n</ModOp>\n".to_owned()
}

/// Append one `<Item><Asset>…</Asset>[comment]</Item>` entry.
pub(super) fn push_asset_item(out: &mut String, asset: Guid, comment: Option<&str>) {
    let _ = writeln!(out, "<Item>\n<Asset>{asset}</Asset>");
    if let Some(comment) = comment {
        let _ = writeln!(out, "<!-- {} -->", xml_comment_text(comment));
    }
    out.push_str("</Item>\n");
}

/// Action block for `OUTPUTTRIGGEROBJECT`, `OUTPUTTRIGGERUNLOCKED` and
/// `OUTPUTTRIGGERPOPULATION` (only one of `UnhideAssets`/`UnlockAssets`).
pub(super) fn push_single_action(
    out: &mut String,
    role: TriggerRole,
    target: Guid,
    options: &TriggerOutputOptions,
    names: &TriggerNames,
) {
    let container = match role {
        TriggerRole::Unhide => "UnhideAssets",
        TriggerRole::Unlock => "UnlockAssets",
    };
    out.push_str("<TriggerActions>\n<Item>\n<TriggerAction>\n<Template>ActionUnlockAsset</Template>\n<Values>\n<Action/>\n<ActionUnlockAsset>\n");
    let _ = writeln!(out, "<{container}>");
    if let Some(passive) = options.passive() {
        push_asset_item(out, passive, Some("Passive trade list"));
    }
    push_asset_item(out, target, Some(&names.text_for(target)));
    if let Some(chain) = options.chain() {
        push_asset_item(out, chain, Some("Production Chain"));
    }
    let _ = writeln!(out, "</{container}>");
}

/// `OUTPUTTRIGGERTRUE` body (lines 54733–54778).
pub(super) fn render_true(
    asset: Guid,
    trigger_guid: Guid,
    options: &TriggerOutputOptions,
    names: &TriggerNames,
) -> String {
    let mut out = format!(
        "<ModOp Type=\"{}\" GUID='{}'>\n",
        modtool_core::modop_type::ADD_NEXT_SIBLING,
        options.anchor_guid
    );
    out.push_str(&header(trigger_guid));
    out.push_str("<Template>ConditionAlwaysTrue</Template>\n<Values>\n<Condition/>\n</Values>\n</TriggerCondition>\n<TriggerActions>\n<Item>\n<TriggerAction>\n<Template>ActionUnlockAsset</Template>\n<Values>\n<Action/>\n<ActionUnlockAsset>\n");
    // UnhideAssets: passive (no comment) and chain (no comment) are emitted
    // here exactly as in 5.5; only the UnlockAssets items carry comments.
    out.push_str("<UnhideAssets>\n");
    if let Some(passive) = options.passive() {
        push_asset_item(&mut out, passive, None);
    }
    push_asset_item(&mut out, asset, None);
    if let Some(chain) = options.chain() {
        push_asset_item(&mut out, chain, None);
    }
    out.push_str("</UnhideAssets>\n<UnlockAssets>\n");
    if let Some(passive) = options.passive() {
        push_asset_item(&mut out, passive, None);
    }
    push_asset_item(&mut out, asset, Some(&names.text_for(asset)));
    if let Some(chain) = options.chain() {
        push_asset_item(&mut out, chain, Some("Production Chain"));
    }
    out.push_str("</UnlockAssets>\n");
    let _ = writeln!(
        out,
        "<AdditionalParticipants>{ADDITIONAL_PARTICIPANTS}</AdditionalParticipants>"
    );
    out.push_str(&trigger_footer_xml());
    out
}

/// `OUTPUTTRIGGEROBJECT` body (lines 54825–54874).
pub(super) fn render_object(
    role: TriggerRole,
    target: TriggerTarget,
    asset: Guid,
    trigger_guid: Guid,
    options: &TriggerOutputOptions,
    names: &TriggerNames,
) -> String {
    let target_guid = target.effective_guid().unwrap_or(asset);
    let amount = target.resolved_amount();
    let mut out = format!(
        "<ModOp Type=\"{}\" GUID='{}'>\n",
        modtool_core::modop_type::ADD_NEXT_SIBLING,
        options.anchor_guid
    );
    out.push_str(&header(trigger_guid));
    out.push_str("<Template>ConditionEvent</Template>\n<Values>\n<Condition/>\n<ConditionEvent>\n<ConditionEvent>ObjectBuilt</ConditionEvent>\n");
    let _ = writeln!(out, "<ContextAsset>{target_guid}</ContextAsset>");
    let _ = writeln!(
        out,
        "<!-- {} -->",
        xml_comment_text(&names.text_for(target_guid))
    );
    let _ = writeln!(out, "<EventCount>{amount}</EventCount>");
    out.push_str("</ConditionEvent>\n<ConditionPropsNegatable/>\n</Values>\n</TriggerCondition>\n");
    push_single_action(&mut out, role, asset, options, names);
    out.push_str(&trigger_footer_xml());
    out
}

/// `OUTPUTTRIGGERUNLOCKED` body (lines 54888–54935).
pub(super) fn render_unlocked(
    role: TriggerRole,
    target: TriggerTarget,
    asset: Guid,
    trigger_guid: Guid,
    options: &TriggerOutputOptions,
    names: &TriggerNames,
) -> String {
    let target_guid = target.effective_guid().unwrap_or(asset);
    let mut out = format!(
        "<ModOp Type=\"{}\" GUID='{}'>\n",
        modtool_core::modop_type::ADD_NEXT_SIBLING,
        options.anchor_guid
    );
    out.push_str(&header(trigger_guid));
    out.push_str(
        "<Template>ConditionUnlocked</Template>\n<Values>\n<Condition/>\n<ConditionUnlocked>\n",
    );
    let _ = writeln!(out, "<UnlockNeeded>{target_guid}</UnlockNeeded>");
    let _ = writeln!(
        out,
        "<!-- {} -->",
        xml_comment_text(&names.text_for(target_guid))
    );
    out.push_str(
        "</ConditionUnlocked>\n<ConditionPropsNegatable/>\n</Values>\n</TriggerCondition>\n",
    );
    push_single_action(&mut out, role, asset, options, names);
    out.push_str(&trigger_footer_xml());
    out
}

/// `OUTPUTTRIGGERPOPULATION` body (lines 54951–54996).
pub(super) fn render_population(
    role: TriggerRole,
    target: TriggerTarget,
    asset: Guid,
    trigger_guid: Guid,
    options: &TriggerOutputOptions,
    names: &TriggerNames,
) -> String {
    let target_guid = target.effective_guid().unwrap_or(asset);
    let amount = target.resolved_amount();
    let mut out = format!(
        "<ModOp Type=\"{}\" GUID='{}'>\n",
        modtool_core::modop_type::ADD_NEXT_SIBLING,
        options.anchor_guid
    );
    out.push_str(&header(trigger_guid));
    out.push_str("<Template>ConditionPlayerCounter</Template>\n<Values>\n<Condition/>\n<ConditionPlayerCounter>\n<PlayerCounter>PopulationByLevel</PlayerCounter>\n");
    let _ = writeln!(out, "<Context>{target_guid}</Context>");
    let _ = writeln!(out, "<CounterAmount>{amount}</CounterAmount>");
    out.push_str("</ConditionPlayerCounter>\n</Values>\n</TriggerCondition>\n");
    push_single_action(&mut out, role, asset, options, names);
    out.push_str(&trigger_footer_xml());
    out
}

/// Render one trigger `ModOp` fragment with the exact `OUTPUTTRIGGER*` bytes.
///
/// * `asset` is the `$GUID` argument: the asset unlocked/unhidden by the
///   trigger (also the target of the always-true fallback and of
///   `OUTPUTTRIGGERTRUE`).
/// * `trigger_guid` is the freshly allocated trigger asset GUID
///   (`GETFREEGUID` in `OUTPUTTRIGGERHEADER`).
/// * A missing or zero target on `Object`/`Unlocked`/`Population` reproduces
///   the `Return OUTPUTTRIGGERTRUE(...)` fallback.
///
/// The returned text includes the trailing newline (the 5.5 `FileWriteLine`
/// boundary after `BEAUTIFYXML` normalization).
pub fn render_trigger_fragment(
    fragment: &TriggerFragment,
    asset: Guid,
    trigger_guid: Guid,
    options: &TriggerOutputOptions,
    names: &TriggerNames,
) -> String {
    match fragment {
        TriggerFragment::AlwaysTrue => render_true(asset, trigger_guid, options, names),
        TriggerFragment::Object { role, target } => match target.effective_guid() {
            Some(_) => render_object(*role, *target, asset, trigger_guid, options, names),
            None => render_true(asset, trigger_guid, options, names),
        },
        TriggerFragment::Unlocked { role, target } => match target.effective_guid() {
            Some(_) => render_unlocked(*role, *target, asset, trigger_guid, options, names),
            None => render_true(asset, trigger_guid, options, names),
        },
        TriggerFragment::Population { role, target } => match target.effective_guid() {
            Some(_) => render_population(*role, *target, asset, trigger_guid, options, names),
            None => render_true(asset, trigger_guid, options, names),
        },
    }
}

// ---------------------------------------------------------------------------
// OUTPUTTRIGGERS / MODCREATETRIGGER
// ---------------------------------------------------------------------------

/// One trigger emitted by `OUTPUTTRIGGERS`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeneratedTrigger {
    /// Allocated trigger asset GUID (`GETFREEGUID($G_BASEGUID)`).
    pub guid: Guid,
    /// Unhide/unlock role used for `$GGUIDCOLLECTOR`.
    pub role: TriggerRole,
    /// Effective condition emitted (after fallback).
    pub kind: TriggerOutputKind,
    /// `true` when a missing target caused the `OUTPUTTRIGGERTRUE` fallback.
    pub fallback: bool,
    /// Effective target for non-true conditions.
    pub target: Option<TriggerTarget>,
    /// Exact `OUTPUTTRIGGER*` fragment bytes.
    pub xml: String,
}

/// Result of `OUTPUTTRIGGERS` (lines 54791–54812).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerGeneration {
    /// Asset being unlocked/unhidden.
    pub asset_guid: Guid,
    /// Mode that was selected in the UI.
    pub mode: TriggerMode,
    /// Emitted triggers in file order.
    pub triggers: Vec<GeneratedTrigger>,
    /// Exact `$GGUIDCOLLECTOR` segment, e.g. `"1400000000 (trigger unhide);…"`.
    pub collector: String,
}

impl TriggerGeneration {
    /// Wrap the fragments in `<ModOps>…</ModOps>` exactly as `MODCREATETRIGGER`
    /// does before `XML_OUTPUTTRIGGERRESET`/`BEAUTIFYXML`.
    pub fn modops_xml(&self) -> String {
        let mut out = String::from("<ModOps>\n");
        for trigger in &self.triggers {
            out.push_str(&trigger.xml);
        }
        out.push_str("</ModOps>\n");
        out
    }

    /// All allocated trigger GUIDs in emission order.
    pub fn guids(&self) -> impl Iterator<Item = Guid> + '_ {
        self.triggers.iter().map(|trigger| trigger.guid)
    }
}

/// `OUTPUTTRIGGERS` (lines 54791–54812): plan and render the triggers for the
/// current state, allocating one GUID per trigger in order.
///
/// * `Objects` → `ConditionEvent` unhide then unlock.
/// * `Unlock` → `ConditionUnlocked` unhide then unlock.
/// * `Population` → `ConditionPlayerCounter` unhide then unlock.
/// * `AlwaysTrue` → one `OUTPUTTRIGGERTRUE` logged as `trigger unlock`.
///
/// A missing/zero target for either half keeps the legacy line in the
/// collector at that position and emits an always-true trigger (flagged with
/// [`GeneratedTrigger::fallback`]).
pub fn generate_triggers(
    registry: &mut GuidRegistry,
    asset: Guid,
    state: &TriggerState,
    options: &TriggerOutputOptions,
    names: &TriggerNames,
) -> Result<TriggerGeneration, TriggerError> {
    let plans: Vec<(TriggerFragment, TriggerRole)> = match state.mode {
        TriggerMode::AlwaysTrue | TriggerMode::Unset => {
            vec![(TriggerFragment::AlwaysTrue, TriggerRole::Unlock)]
        }
        TriggerMode::Objects => vec![
            (
                TriggerFragment::Object {
                    role: TriggerRole::Unhide,
                    target: state.unhide_object,
                },
                TriggerRole::Unhide,
            ),
            (
                TriggerFragment::Object {
                    role: TriggerRole::Unlock,
                    target: state.unlock_object,
                },
                TriggerRole::Unlock,
            ),
        ],
        TriggerMode::Unlock => vec![
            (
                TriggerFragment::Unlocked {
                    role: TriggerRole::Unhide,
                    target: state.unhide_object,
                },
                TriggerRole::Unhide,
            ),
            (
                TriggerFragment::Unlocked {
                    role: TriggerRole::Unlock,
                    target: state.unlock_object,
                },
                TriggerRole::Unlock,
            ),
        ],
        TriggerMode::Population => vec![
            (
                TriggerFragment::Population {
                    role: TriggerRole::Unhide,
                    target: state.unhide_population,
                },
                TriggerRole::Unhide,
            ),
            (
                TriggerFragment::Population {
                    role: TriggerRole::Unlock,
                    target: state.unlock_population,
                },
                TriggerRole::Unlock,
            ),
        ],
    };

    let mut triggers = Vec::with_capacity(plans.len());
    let mut collector = String::new();
    for (fragment, role) in plans {
        let trigger_guid = registry.allocate_for(format!("trigger {}", role.collector_label()))?;
        let kind = fragment.output_kind();
        let xml = render_trigger_fragment(&fragment, asset, trigger_guid, options, names);
        let _ = write!(collector, "{trigger_guid} ({});", role.collector_label());
        triggers.push(GeneratedTrigger {
            guid: trigger_guid,
            role,
            kind,
            fallback: fragment.is_fallback(),
            target: fragment.effective_target(),
            xml,
        });
    }
    Ok(TriggerGeneration {
        asset_guid: asset,
        mode: state.mode,
        triggers,
        collector,
    })
}

/// Options for `MODCREATETRIGGER` / `create_trigger_document`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerCreateOptions {
    /// Per-fragment rendering options (anchor, passive GUID, chain GUID).
    pub output: TriggerOutputOptions,
    /// `$G_CREATE_RESET_TRIGGER`: append an `XML_OUTPUTTRIGGERRESET` register
    /// trigger referencing every trigger written to the document.
    pub create_reset_trigger: bool,
}

impl TriggerCreateOptions {
    /// Enable the reset trigger (the legacy `resettriggers=1` setting).
    pub fn with_reset_trigger(mut self, create: bool) -> Self {
        self.create_reset_trigger = create;
        self
    }
}

/// A fully composed trigger ModOps document (`MODCREATETRIGGER`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriggerDocument {
    /// Generated fragments, GUIDs and the collector segment.
    pub generation: TriggerGeneration,
    /// Complete `<ModOps>…</ModOps>` text (including the optional reset trigger).
    pub xml: String,
    /// GUID of the appended `ActionRegisterTrigger` reset trigger, when enabled.
    pub reset_guid: Option<Guid>,
}

/// `MODCREATETRIGGER` (lines 54782–54790): build the complete trigger
/// document in memory, optionally appending the reset trigger before
/// validation.
///
/// The result is validated with [`ModOpsDocument`] (replacing the unchecked
/// legacy file write).
pub fn create_trigger_document(
    registry: &mut GuidRegistry,
    asset: Guid,
    state: &TriggerState,
    options: &TriggerCreateOptions,
    names: &TriggerNames,
) -> Result<TriggerDocument, TriggerError> {
    let generation = generate_triggers(registry, asset, state, &options.output, names)?;
    let mut xml = generation.modops_xml();
    let mut reset_guid = None;
    if options.create_reset_trigger {
        match append_trigger_reset_xml(&xml, registry)? {
            TriggerResetOutcome::Appended {
                reset_guid: allocated,
                xml: updated,
            } => {
                reset_guid = Some(allocated);
                xml = updated;
            }
            TriggerResetOutcome::Disabled | TriggerResetOutcome::NoTriggerAssets => {}
        }
    }
    let parsed = ModOpsDocument::parse(&xml)
        .map_err(|error| TriggerError::InvalidGeneratedXml(error.to_string()))?;
    if parsed.has_errors() {
        let issues: Vec<_> = parsed.errors().cloned().collect();
        return Err(TriggerError::InvalidGeneratedXml(
            modtool_mods::summarize_issues(&issues),
        ));
    }
    Ok(TriggerDocument {
        generation,
        xml,
        reset_guid,
    })
}

/// Result of writing a trigger file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriggerFileOutcome {
    /// Destination path that was written atomically.
    pub path: PathBuf,
    /// Validated document content and generation details.
    pub document: TriggerDocument,
}

/// `BEAUTIFYXML` at the end of `MODCREATETRIGGER` (54789).
pub(crate) fn beautify_triggers(xml: &str) -> Result<String, TriggerError> {
    beautify_modops(xml).map_err(|error| TriggerError::InvalidGeneratedXml(error.to_string()))
}

/// `MODCREATETRIGGER` (lines 54782–54790): create the trigger document and
/// write it in the layout of `BeautifyXML.exe`. Missing parent directories are created.
pub fn create_trigger_file(
    path: &Path,
    registry: &mut GuidRegistry,
    asset: Guid,
    state: &TriggerState,
    options: &TriggerCreateOptions,
    names: &TriggerNames,
) -> Result<TriggerFileOutcome, TriggerError> {
    let mut document = create_trigger_document(registry, asset, state, options, names)?;
    document.xml = beautify_triggers(&document.xml)?;
    write_atomic(path, document.xml.as_bytes())?;
    Ok(TriggerFileOutcome {
        path: path.to_path_buf(),
        document,
    })
}

// ---------------------------------------------------------------------------
// XML_OUTPUTTRIGGERRESET
// ---------------------------------------------------------------------------

/// Collect the `Standard/GUID` of every `<Asset>` whose direct `<Template>`
/// is `Trigger`, in document order (`XML_OUTPUTTRIGGERRESET` line 54673).
///
/// Empty GUID elements are skipped; a non-empty non-numeric value is an error
/// (`InvalidValue`).
pub fn trigger_asset_guids_in_document(document: &Document) -> Result<Vec<Guid>, TriggerError> {
    let mut guids = Vec::new();
    for node in all_element_nodes(document) {
        if !is_trigger_asset_node(document, node) {
            continue;
        }
        let Some(text) = value_at_path(document, node, &["Values", "Standard", "GUID"]) else {
            continue;
        };
        let guid = parse_guid_text(&text).ok_or_else(|| TriggerError::InvalidValue {
            field: "trigger asset GUID".to_owned(),
            value: text,
        })?;
        guids.push(guid);
    }
    Ok(guids)
}

/// `XML_OUTPUTTRIGGERRESET` (lines 54677–54703): build the reset-register
/// `ModOp` that unlocks all trigger assets in `trigger_assets` through
/// `ActionRegisterTrigger` items.
///
/// The element structure and child order follow the source:
/// `ModOp[Type=addnextSibling, GUID=130248] → Asset → Template,
/// Values → Standard(GUID, Name="Register"), Trigger(TriggerCondition
/// (Template=ConditionAlwaysTrue, Values(Condition, ConditionAlwaysTrue)),
/// TriggerActions(Item*(TriggerAction(Template=ActionRegisterTrigger,
/// Values(Action, ActionRegisterTrigger(TriggerAsset*)))))), TriggerSetup`.
/// Ends with a newline.
pub fn render_trigger_reset_modop(reset_guid: Guid, trigger_assets: &[Guid]) -> String {
    let mut out = format!(
        "<ModOp Type=\"{}\" GUID=\"{}\">\n<Asset>\n<Template>Trigger</Template>\n<Values>\n<Standard>\n<GUID>{reset_guid}</GUID>\n<Name>{REGISTER_TRIGGER_NAME}</Name>\n</Standard>\n<Trigger>\n<TriggerCondition>\n<Template>ConditionAlwaysTrue</Template>\n<Values>\n<Condition/>\n<ConditionAlwaysTrue/>\n</Values>\n</TriggerCondition>\n<TriggerActions>\n",
        modtool_core::modop_type::ADD_NEXT_SIBLING,
        TRIGGER_RESET_ANCHOR_GUID
    );
    for asset in trigger_assets {
        out.push_str("<Item>\n<TriggerAction>\n<Template>ActionRegisterTrigger</Template>\n<Values>\n<Action/>\n<ActionRegisterTrigger>\n");
        let _ = writeln!(out, "<TriggerAsset>{asset}</TriggerAsset>");
        out.push_str("</ActionRegisterTrigger>\n</Values>\n</TriggerAction>\n</Item>\n");
    }
    out.push_str("</TriggerActions>\n</Trigger>\n<TriggerSetup/>\n</Values>\n</Asset>\n</ModOp>\n");
    out
}

/// Outcome of `XML_OUTPUTTRIGGERRESET` (including the `resettriggers` flag
/// check of line 54669, which the file-level API applies via `enabled`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TriggerResetOutcome {
    /// `$G_CREATE_RESET_TRIGGER = 0`: nothing was read or written.
    Disabled,
    /// The document contains no `Template=Trigger` assets: nothing was
    /// allocated or written (legacy returned `0`).
    NoTriggerAssets,
    /// A reset trigger was appended.
    Appended {
        /// GUID allocated for the register trigger (`GETFREEGUID()`).
        reset_guid: Guid,
        /// Complete updated document text.
        xml: String,
    },
}

impl TriggerResetOutcome {
    /// GUID of the reset trigger if one was appended.
    pub fn reset_guid(&self) -> Option<Guid> {
        match self {
            Self::Appended { reset_guid, .. } => Some(*reset_guid),
            Self::Disabled | Self::NoTriggerAssets => None,
        }
    }

    /// Updated document text if a reset trigger was appended.
    pub fn xml(&self) -> Option<&str> {
        match self {
            Self::Appended { xml, .. } => Some(xml),
            Self::Disabled | Self::NoTriggerAssets => None,
        }
    }
}

/// `XML_OUTPUTTRIGGERRESET` (lines 54668–54704) operating on in-memory XML.
///
/// Returns [`TriggerResetOutcome::NoTriggerAssets`] when there is nothing to
/// register (no GUID is allocated). The reset `ModOp` is appended immediately
/// before the root closing tag; every other byte of the input is preserved.
/// A non-UTF-8 XML declaration is rewritten to `encoding="utf-8"` because the
/// result is UTF-8 text. Input must be well-formed (the legacy MSXML loader
/// rejected malformed files and returned `0`).
pub fn append_trigger_reset_xml(
    xml: &str,
    registry: &mut GuidRegistry,
) -> Result<TriggerResetOutcome, TriggerError> {
    let document = parse_utf8_document(xml, "<trigger document>")?;
    append_trigger_reset_document(&document, registry)
}

pub(super) fn append_trigger_reset_document(
    document: &Document,
    registry: &mut GuidRegistry,
) -> Result<TriggerResetOutcome, TriggerError> {
    let root = modops_root(document)?;
    let trigger_guids = trigger_asset_guids_in_document(document)?;
    if trigger_guids.is_empty() {
        return Ok(TriggerResetOutcome::NoTriggerAssets);
    }
    let reset_guid = registry.allocate_for("trigger reset")?;
    let reset_xml = render_trigger_reset_modop(reset_guid, &trigger_guids);

    let mut text = document.to_string();
    normalize_utf8_declaration(&mut text, document);
    let close_tag = format!("</{root}>");
    let Some(close_pos) = text.rfind(&close_tag) else {
        return Err(TriggerError::MalformedXml {
            context: "<trigger document>".to_owned(),
            detail: format!("root closing tag {close_tag} not found"),
        });
    };
    let mut updated = String::with_capacity(text.len() + reset_xml.len() + 1);
    updated.push_str(&text[..close_pos]);
    if !updated.ends_with('\n') {
        updated.push('\n');
    }
    updated.push_str(&reset_xml);
    updated.push_str(&text[close_pos..]);

    // Verify the spliced document before returning it: well-formed, same root,
    // and a trigger asset with the newly allocated GUID now exists.
    let verify = Document::parse(&updated).map_err(|error| TriggerError::Xml {
        context: "<updated trigger document>".to_owned(),
        error,
    })?;
    if !verify.is_well_formed() {
        let detail = verify
            .diagnostics()
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("; ");
        return Err(TriggerError::MalformedXml {
            context: "<updated trigger document>".to_owned(),
            detail,
        });
    }
    let verify_root = verify
        .root_element()
        .and_then(|node| verify.name(node))
        .unwrap_or("")
        .to_owned();
    if verify_root != root {
        return Err(TriggerError::UnsupportedRoot { found: verify_root });
    }
    let guids_after = trigger_asset_guids_in_document(&verify)?;
    if !guids_after.contains(&reset_guid) {
        return Err(TriggerError::MalformedXml {
            context: "<updated trigger document>".to_owned(),
            detail: "reset trigger was not inserted before the root closing tag".to_owned(),
        });
    }
    Ok(TriggerResetOutcome::Appended {
        reset_guid,
        xml: updated,
    })
}

/// Rewrite a non-UTF-8 XML declaration when the output is UTF-8 text.
pub(super) fn normalize_utf8_declaration(text: &mut String, document: &Document) {
    let Some(declaration) = document.xml_declaration() else {
        return;
    };
    let lowercase = declaration.to_ascii_lowercase();
    if !lowercase.contains("encoding") || lowercase.contains("utf-8") || lowercase.contains("utf8")
    {
        return;
    }
    if let Some(start) = text.find("<?xml")
        && let Some(relative_end) = text[start..].find("?>")
    {
        let end = start + relative_end + 2;
        text.replace_range(start..end, "<?xml version=\"1.0\" encoding=\"utf-8\"?>");
    }
}
