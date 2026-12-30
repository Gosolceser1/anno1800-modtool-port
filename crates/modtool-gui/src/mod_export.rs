//! What every editor adds to a mod it saves: author, `<ModTool>` block, model
//! and the settings of the `CREATEMOD` window.

use std::fs;
use std::path::{Path, PathBuf};

use modtool_core::asset_xml::Document;
use modtool_features::export::{ExportLayout, ModToolData, ModelRequest, SaveXml};
use modtool_features::settings::Settings;
use modtool_mods::compiler::LegacyEditor;

use crate::createmod_ui::{CreateModRequest, CreateModResult};
use crate::loader::LoadedCatalog;
use crate::resources::Resources;

/// `$G_MOD_AUTHOR` default (38960).
pub const DEFAULT_AUTHOR: &str = "Pogobuckel";

/// Author for the `<ModTool>` block (`ModToolAuthor`, `$G_MOD_AUTHOR`):
/// `Settings::load(<settings_app_root>)` user name, falling back to
/// [`DEFAULT_AUTHOR`].
pub(crate) fn modtool_author(resources: &Resources) -> String {
    let root = crate::settings_ui::settings_app_root(resources);
    Settings::load(&root)
        .ok()
        .map(|load| load.settings.user_name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| DEFAULT_AUTHOR.to_owned())
}

/// Shared `<ModTool>` values for every editor export: `ModToolVersion`
/// (`$G_VERSION`), `ModToolAuthor` and `ModToolTrigger` (`GETTRIGGERS()` plus
/// the eight target fields). Each editor fills its mode-specific fields.
pub(crate) fn base_modtool_data(
    author: &str,
    trigger_state: modtool_features::triggers::TriggerState,
) -> ModToolData {
    ModToolData {
        version: Some(modtool_features::settings::APP_VERSION.to_owned()),
        author: Some(author.to_owned()),
        trigger_state: Some(trigger_state),
        ..Default::default()
    }
}

/// `SAVEMODTOOLDATA` (48733–48851): replace/insert the `<ModTool>` block of
/// the first `<ModOp>/<Asset>` in `output` and merge its validation lint
/// notes into `notes`. Errors are reported in `notes` and leave `output`
/// unchanged.
pub(crate) fn apply_export_modtool_block(
    output: &mut String,
    editor: LegacyEditor,
    data: &ModToolData,
    author: &str,
    notes: &mut Vec<String>,
) {
    match crate::quicksave::apply_modtool_data_to_xml(output, editor, data, author) {
        Ok((xml, lint)) => {
            *output = xml;
            notes.extend(lint);
        }
        Err(error) => notes.push(format!("ModTool block not written: {error}")),
    }
}

/// Writable `@ScriptDir` for F14 `CREATEMOD` exports: test override or the
/// settings sandbox root (never the read-only shipped tree).
pub(crate) fn export_app_root(resources: &Resources, override_root: Option<&Path>) -> PathBuf {
    override_root
        .map(Path::to_path_buf)
        .unwrap_or_else(|| crate::settings_ui::settings_app_root(resources))
}

/// Export layout rooted at `app_root` with the session author/version and the
/// persisted `$G_MODTOOL_FIRST` sorter preference.
pub(crate) fn export_layout(app_root: &Path, author: &str) -> ExportLayout {
    let modtool_first = Settings::load(app_root)
        .map(|load| load.settings.modtool_first)
        .unwrap_or(true);
    ExportLayout::new(app_root)
        .with_author(author)
        .with_version(modtool_features::settings::APP_VERSION)
        .with_modtool_first(modtool_first)
}

/// Seed `<app_root>/res/modtool.tag` from the read-only shipped `res/` (never
/// the reverse) so `CREATEMODTAG` has its `[ModTool]` header.
pub(crate) fn ensure_export_resources(
    resources: &Resources,
    app_root: &Path,
) -> Result<(), String> {
    if is_shipped_app_dir(app_root, resources) {
        return Err(format!(
            "refusing to export into the read-only shipped ModTool tree: {}",
            app_root.display()
        ));
    }
    let target = app_root.join("res").join("modtool.tag");
    if target.is_file() {
        return Ok(());
    }
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
    }
    let seed = resources
        .res_dir
        .as_ref()
        .map(|res| res.join("modtool.tag"))
        .filter(|path| path.is_file());
    match seed {
        Some(seed) => fs::copy(&seed, &target)
            .map(|_| ())
            .map_err(|error| format!("cannot copy {}: {error}", seed.display())),
        None => fs::write(&target, b"[ModTool]\r\n")
            .map_err(|error| format!("cannot write {}: {error}", target.display())),
    }
}

/// True when `app_dir` lies inside the read-only shipped `ModTool_5.5/` tree
/// (the same guard as `startup::guard_writable_app_dir`). Startup exit cleanup
/// must never rewrite shipped files.
pub(crate) fn is_shipped_app_dir(app_dir: &Path, resources: &Resources) -> bool {
    if let Some(shipped) = &resources.modtool_dir
        && path_is_within(app_dir, shipped)
    {
        return true;
    }
    if let Some(workspace) = &resources.workspace_root
        && path_is_within(app_dir, &workspace.join("ModTool_5.5"))
    {
        return true;
    }
    false
}

fn path_is_within(path: &Path, base: &Path) -> bool {
    let absolute_path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let absolute_base = std::path::absolute(base).unwrap_or_else(|_| base.to_path_buf());
    absolute_path.starts_with(&absolute_base)
}

/// Fill the F14 install defaults from `AssetEditor.ini` (`autoinstall`,
/// `backup_mods`, `gamepath\mods` → `$GGANNOPATH\mods`). The caller builds the
/// rest of the request with `CreateModRequest::new`.
pub(crate) fn apply_create_mod_install_defaults(
    request: &mut CreateModRequest,
    resources: &Resources,
    app_root: &Path,
) {
    let settings = Settings::load(app_root)
        .map(|load| load.settings)
        .or_else(|_| {
            Settings::load(&crate::settings_ui::settings_app_root(resources))
                .map(|load| load.settings)
        })
        .unwrap_or_default();
    request.install.auto_install = settings.auto_install;
    request.install.backup_existing = settings.backup_mods;
    request.install.mods_dir = crate::paths::install_dir(resources);
}

/// Model file of asset `guid` (`OUTPUTMODEL` / `XGETMODELSTRING`,
/// 54613–54667): the loaded catalog first, then the `EditorFiles/_tAll` cache.
pub(crate) fn model_path_for_guid(
    loaded: Option<&LoadedCatalog>,
    editor_files: Option<&Path>,
    guid: &str,
) -> Option<String> {
    let guid = guid.trim();
    if guid.is_empty() {
        return None;
    }
    loaded
        .and_then(|loaded| {
            let (record_index, asset) = loaded
                .catalog
                .assets
                .iter()
                .enumerate()
                .find(|(_, asset)| asset.guid == guid)?;
            let node = loaded.index.node_for_record(record_index, asset)?;
            loaded
                .document
                .path_text(
                    node,
                    &["Values", "Object", "Variations", "Item", "Filename"],
                )
                .map(|text| text.trim().to_owned())
                .filter(|text| !text.is_empty())
        })
        .or_else(|| cached_model_file(editor_files, guid))
}

/// `OUTPUTMODEL`/`XGETMODELSTRING` 54613–54667: the first
/// `Object/Variations/Item/Filename` in an `EditorFiles/_tAll/<GUID> [*` cache
/// file for a selected model GUID.
fn cached_model_file(editor_files: Option<&Path>, model_guid: &str) -> Option<String> {
    let editor_files = editor_files?;
    let dir = editor_files.join("_tAll");
    let entries = fs::read_dir(&dir).ok()?;
    let prefix = format!("{model_guid} [");
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with(&prefix) || !name.ends_with(".xml") {
            continue;
        }
        let Ok(contents) = modtool_core::autoit::read_text(entry.path()) else {
            continue;
        };
        let mut inside_object = false;
        for line in contents.lines() {
            let trimmed = line.trim();
            if trimmed.contains("<Object>") {
                inside_object = true;
                continue;
            }
            if inside_object {
                if trimmed.contains("</Object>") {
                    break;
                }
                if let Some(start) = trimmed.find("<Filename>") {
                    let rest = &trimmed[start + "<Filename>".len()..];
                    if let Some(end) = rest.find("</Filename>") {
                        return Some(rest[..end].to_owned());
                    }
                }
            }
        }
    }
    None
}

/// `CREATEMOD` 53278 → `FIXMODEL`: package the exported object's model.
///
/// The files come from the ModTool `modgraphics` folder. An original game model
/// that was never extracted there is left out: the game already has it. A
/// custom model is always requested, so a missing file is reported.
pub(crate) fn attach_export_model(
    request: &mut CreateModRequest,
    resources: &Resources,
    app_root: &Path,
    zero_terrain_height: bool,
) {
    let Some(model) = exported_model_path(&request.export.save) else {
        return;
    };
    let normalized = model.replace('\\', "/");
    let custom = normalized.contains("modgraphics");
    let relative = normalized.replace("modgraphics", "graphics");
    let source = [
        Some(app_root.join("modgraphics")),
        crate::icon_ui::resolve_modgraphics_dir(resources),
    ]
    .into_iter()
    .flatten()
    .find(|root| root.join(&relative).is_file());
    // 53150: `$ODICTCFG` holds the models of the game's own objects.
    request.install.model_is_original = is_game_model(app_root, &normalized).unwrap_or(!custom);
    if source.is_none() && !custom {
        return;
    }
    request.export.layout.model_source_dir = source;
    let mut fix = ModelRequest::new(normalized);
    fix.zero_terrain_height = zero_terrain_height;
    request.export.model = Some(fix);
}

/// Model file written in the exported asset (first ModOp of the save XML).
fn exported_model_path(save: &SaveXml) -> Option<String> {
    let SaveXml::Inline(xml) = save else {
        return None;
    };
    let document = Document::parse(xml).ok()?;
    let operation = document.child(document.root_element()?, "ModOp")?;
    document
        .path_text(
            operation,
            &[
                "Asset",
                "Values",
                "Object",
                "Variations",
                "Item",
                "Filename",
            ],
        )
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
}

/// Whether a game object uses this model (`Temp/modelsCFG.cache`, 44346);
/// `None` without that file.
fn is_game_model(app_root: &Path, model: &str) -> Option<bool> {
    let cache =
        modtool_core::autoit::read_text(app_root.join("Temp").join("modelsCFG.cache")).ok()?;
    let mut entries = cache.lines().filter_map(|line| line.split_once("->"));
    Some(entries.any(|(guid, path)| {
        let game = guid
            .trim()
            .parse::<u32>()
            .is_ok_and(|guid| guid < modtool_features::export::BASE_GUID_LOWEST);
        game && path.trim().replace('\\', "/") == model
    }))
}

/// Status lines recorded after the F14 dialog closes with a result.
pub(crate) fn create_mod_export_status(result: &CreateModResult) -> String {
    format!(
        "createmod_ok: true\nexport_ok: true\nexport_path: {}\nexport_mod_name: {}\nexport_folder_name: {}\nexport_files: {}\nexport_texts_files: {}\nexport_replaced: {}\nexport_overwritten_guid: {}\nexport_removed_wrappers: {}\nexport_auto_install_models: {}\nexport_warnings: {:?}\n",
        result.mod_dir.display(),
        result.mod_name,
        result.folder_name,
        result.files.len(),
        result.texts_files,
        result.replaced_existing,
        result.overwritten_guid.as_deref().unwrap_or(""),
        result.removed_wrappers,
        result.auto_install_models,
        result.warnings
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `SAVEMODTOOLDATA` (48733–48851): the shared helper inserts the
    /// `<ModTool>` block inside the first `<ModOp>/<Asset>` with the shared
    /// version/author/trigger values and the editor-specific fields.
    #[test]
    fn export_modtool_block_inserts_shared_and_editor_fields() {
        let mut output = "<?xml version=\"1.0\"?>\n<!-- Author: Pogobuckel -->\n<ModOps>\n<ModOp GUID='114341' Type=\"addNextSibling\">\n<Asset>\n<Template>Product</Template>\n<Values>\n<Standard><GUID>1400000000</GUID><Name>Test</Name></Standard>\n</Values>\n</Asset>\n</ModOp>\n</ModOps>\n".to_owned();
        let author = "Fallback Author".to_owned();
        let data = modtool_features::export::ModToolData {
            product_lists: vec![("112790".to_owned(), "1".to_owned())],
            regions: Some(modtool_features::export::region_string(
                true, false, false, false,
            )),
            ..base_modtool_data(&author, crate::trigger_output::TriggerState::default())
        };
        let mut notes = Vec::new();
        apply_export_modtool_block(
            &mut output,
            modtool_mods::compiler::LegacyEditor::Product,
            &data,
            &author,
            &mut notes,
        );
        assert!(notes.is_empty(), "{notes:?}");
        assert!(output.contains("<ModToolVersion>24.10.2022</ModToolVersion>"));
        assert!(output.contains("<ModToolTrigger>"), "{output}");
        assert!(output.contains("<ModToolAuthor>Fallback Author</ModToolAuthor>"));
        assert!(output.contains("<ModToolProductList>112790;1</ModToolProductList>"));
        assert!(output.contains("<ModToolRegions>Moderate</ModToolRegions>"));
        let doc = modtool_core::asset_xml::Document::parse(&output).expect("valid XML");
        let root = doc.root_element().expect("ModOps root");
        let modop = doc.child(root, "ModOp").expect("first ModOp");
        let asset = doc.child(modop, "Asset").expect("first Asset");
        assert_eq!(doc.children_named(asset, "ModTool").count(), 1);
        assert!(crate::packaging::validate_export_modops(&output).is_ok());
    }
}
