//! Saving, adding and deleting a trigger.

use super::*;

/// Result of [`DocklandsController::new_trade_trigger`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriggerCreation {
    /// Allocated trigger GUID.
    pub guid: Guid,
    /// Cleaned display name.
    pub name: String,
    /// New workspace file.
    pub path: PathBuf,
}

/// Result of [`DocklandsController::save_trade_trigger`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TriggerSaveOutcome {
    /// Trigger GUID.
    pub guid: Guid,
    /// Edited file.
    pub path: PathBuf,
    /// Canonical condition saved.
    pub info: TradeTriggerInfo,
}

impl DocklandsController {
    /// `SAVETRADETRIGGER` (69345): write the trade-trigger editor values
    /// into the selected trigger definition file.
    ///
    /// * Only the four editor types are accepted; empty/invalid amounts and
    ///   non-numeric contexts are errors.
    /// * `ImportedGoodAmount` with an empty context uses `120008`.
    /// * The first `<Trigger>` in the file has all direct `<TriggerCondition>`
    ///   children replaced by one canonical condition; `TriggerSetup` and
    ///   unknown siblings are preserved.
    /// * `AlwaysTrue` writes `IsBaseAutoCreateAsset=1` and
    ///   `ConditionAlwaysTrue`; other types write
    ///   `Template=ConditionPlayerCounter` + `Values/ConditionPlayerCounter`.
    pub fn save_trade_trigger(&mut self, guid: Guid) -> Result<TriggerSaveOutcome, DocklandsError> {
        let editor = self.state.trigger_editor.clone();
        let kind = TradeTriggerKind::parse(&editor.type_name);
        if !kind.is_supported() {
            return Err(DocklandsError::UnsupportedTriggerType {
                value: editor.type_name.clone(),
            });
        }
        let amount: Option<u32> = if kind.uses_amount() {
            let value = parse_u32_text(&editor.amount).ok_or_else(|| {
                DocklandsError::InvalidTriggerAmount {
                    trigger_type: editor.type_name.clone(),
                    value: editor.amount.clone(),
                }
            })?;
            Some(value)
        } else {
            None
        };
        let context: Option<Guid> = if kind.uses_context() {
            let raw = editor.context.trim();
            let effective = if raw.is_empty() {
                DEFAULT_IMPORT_GOOD_CONTEXT
            } else {
                raw
            };
            let parsed = parse_positive_guid_text(effective).ok_or_else(|| {
                DocklandsError::InvalidTriggerContext {
                    value: editor.context.clone(),
                }
            })?;
            Some(parsed)
        } else {
            None
        };

        let path = trigger_path_for_guid(&self.config.workspace_dir, guid)?;
        let mut document = read_xml_file(&path)?;
        let root = modops_root(&document, &path)?;
        let trigger = document
            .descendants_named(root, "Trigger")
            .next()
            .ok_or_else(|| DocklandsError::MissingNode {
                element: "Trigger".to_owned(),
                context: path.display().to_string(),
            })?;
        let old_conditions: Vec<NodeId> = document
            .children_named(trigger, "TriggerCondition")
            .collect();
        for node in old_conditions {
            document.remove(node).map_err(edit_error)?;
        }
        let condition = document
            .new_element("TriggerCondition")
            .map_err(edit_error)?;
        append_pretty_child(&mut document, trigger, condition).map_err(edit_error)?;
        if kind == TradeTriggerKind::AlwaysTrue {
            append_pretty_element(&mut document, condition, "IsBaseAutoCreateAsset", "1")
                .map_err(edit_error)?;
            let values = document.new_element("Values").map_err(edit_error)?;
            append_pretty_child(&mut document, condition, values).map_err(edit_error)?;
            append_pretty_element(&mut document, values, "Condition", "").map_err(edit_error)?;
            append_pretty_element(&mut document, values, "ConditionAlwaysTrue", "")
                .map_err(edit_error)?;
        } else {
            append_pretty_element(
                &mut document,
                condition,
                "Template",
                "ConditionPlayerCounter",
            )
            .map_err(edit_error)?;
            let values = document.new_element("Values").map_err(edit_error)?;
            append_pretty_child(&mut document, condition, values).map_err(edit_error)?;
            append_pretty_element(&mut document, values, "Condition", "").map_err(edit_error)?;
            let counter = document
                .new_element("ConditionPlayerCounter")
                .map_err(edit_error)?;
            append_pretty_child(&mut document, values, counter).map_err(edit_error)?;
            append_pretty_element(&mut document, counter, "PlayerCounter", kind.as_str())
                .map_err(edit_error)?;
            append_pretty_element(
                &mut document,
                counter,
                "CounterAmount",
                &amount.unwrap_or(0).to_string(),
            )
            .map_err(edit_error)?;
            if let Some(context) = context {
                append_pretty_element(&mut document, counter, "Context", &context.to_string())
                    .map_err(edit_error)?;
            }
        }
        write_xml_atomic(&path, &document)?;

        let info = TradeTriggerInfo {
            type_name: kind.as_str().to_owned(),
            amount: amount.map(|value| value.to_string()).unwrap_or_default(),
            context: context.map(|value| value.to_string()).unwrap_or_default(),
        };
        self.state.trigger_editor.type_name = info.type_name.clone();
        self.state.trigger_editor.amount = info.amount.clone();
        self.state.trigger_editor.context = info.context.clone();
        self.state.trigger_editor.context_text = self.names.text_for_id(&info.context);
        self.refresh_trigger_button_state();
        if let Some(index) = self.state.triggers.iter().position(|row| row.guid == guid) {
            self.state.selected_trigger = Some(index);
        }
        Ok(TriggerSaveOutcome { guid, path, info })
    }

    /// `SAVENEWTRADETRIGGER` (69330): copy the `1620000105` template to
    /// a new `<GUID> [ImportTrader_<clean name>].xml`, replace the asset GUID,
    /// update the list and select the new trigger.
    ///
    /// The template is validated first, the name is cleaned with
    /// `CLEANSTRING` (`$LOW = 1`), and a missing template or empty name is an
    /// error instead of a silent success.
    pub fn new_trade_trigger(&mut self, name: &str) -> Result<TriggerCreation, DocklandsError> {
        let name = name.trim();
        let clean = clean_string(name, CleanStringMode::Lower);
        if clean.is_empty() || clean == "." || clean == ".." || clean.trim_matches('_').is_empty() {
            return Err(DocklandsError::InvalidName {
                value: name.to_owned(),
                reason: "trigger name is empty or only underscores after CLEANSTRING".to_owned(),
            });
        }
        let template = trigger_template_path(&self.config.workspace_dir)?;
        let mut document = read_xml_file(&template)?;
        let root = modops_root(&document, &template)?;
        let standards: Vec<NodeId> = document.descendants_named(root, "Standard").collect();
        let standard = *standards
            .first()
            .ok_or_else(|| DocklandsError::MissingNode {
                element: "Standard".to_owned(),
                context: template.display().to_string(),
            })?;
        let guid = self
            .registry
            .allocate_for(format!("ImportTrader trigger ({clean})"))?;
        set_unique_child_text(&mut document, standard, "GUID", &guid.to_string())
            .map_err(edit_error)?;
        let file_name = trade_trigger_file_name(guid, &clean);
        let path = self.config.workspace_dir.join(&file_name);
        if path.exists() {
            return Err(DocklandsError::ModExists(path));
        }
        write_xml_atomic(&path, &document)?;
        self.update_trigger_list()?;
        self.select_trigger(guid, false)?;
        Ok(TriggerCreation {
            guid,
            name: clean,
            path,
        })
    }

    /// `DELETETRIGGER` (69909): delete the workspace trigger definition
    /// with this exact GUID and refresh the list.
    ///
    /// A missing selection/empty GUID can no longer delete an unrelated XML
    /// file: the target is resolved by exact GUID among `*ImportTrader*.xml`
    /// files only.
    pub fn delete_trigger(&mut self, guid: Guid) -> Result<(), DocklandsError> {
        let path = trigger_path_for_guid(&self.config.workspace_dir, guid)?;
        fs::remove_file(&path).map_err(|error| io_error(&path, error))?;
        self.update_trigger_list()?;
        self.state.trigger_editor = TradeTriggerEditor::default();
        self.refresh_trigger_button_state();
        Ok(())
    }
}
