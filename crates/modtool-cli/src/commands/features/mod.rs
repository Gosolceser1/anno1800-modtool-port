//! `features` command handlers: expose the ported `modtool-features` backends.
//!
//! Full user-facing reference (flags, JSON shapes, examples):
//! `docs/FEATURES_CLI.md`.
//!
//! | Command | Backend (`modtool-features`) | AutoIt source |
//! |---|---|---|
//! | `features split-assets` | `export::{split_assets, SplitAssetsOptions, SplitTemplateList}` + `modtool-anno::legacy_split::LocalSource` | `SPLITASSETS` 68691–68743 / `AssetSplit.exe` |
//! | `features export-templates` | `export::{export_templates, ExportTemplatesOptions}` | `EXPORTTEMPLATES` 68539–68570 |
//! | `features icons-scan` | `icons::{scan_object_io, IconScanLayout}` + `modmanager::CompatibilityList` | `SCANOBJECTIO` 44783–44853 |
//! | `features icons-library` | `icons::{generate_icon_library, AssetLookups, IconLibrary}` | `GENICONLIB` 43150–43177 |
//! | `features mods-list` | `modmanager::{refresh_modman_lists, mod_find, mod_read_tag, sorter, list_icon}` | `REFRESHMODMANLISTS` 64187–64237, `MODFIND` 47774–47787 |
//! | `features settings-show` | `settings::{Settings::load, AppPaths}` | `INILOAD` data (read-only) |
//! | `features history-parse` | `history::{parse_workspace, HISTORY_MAX}` | `CHECKHISTORY` 58472–58609, `$G_HISTORY_MAX` |
//! | `features assets-origin` | `history::{asset_origin, AssetOrigin}` | `ASSETTYPE` 67514–67522, `REFRESHHISTORY` 58610–58627 |
//! | `features buildmenu-using` | `buildmenu::{BuildMenuLayout, menus_using, production_chains_for_building}` | `MENUSUSING` 47590–47623, `GETPRODCHAIN` 47548–47589 |
//! | `features buildmenu-prodchain` | `buildmenu::{get_prodchain_mode, new_prodchain_load, ChainMode}` | `GETPRODCHAINMODE` 75341–75353, `NEWPRODCHAIN_LOAD` 75354–75427 |
//! | `features translation-create` | `translation::{create_language_xml, LEGACY_TRANSLATION_SEED}` | `CREATELANGXML` 74515–74533 |
//! | `features translation-rows` | `translation::GuiTranslations::{load, translation_rows}` | `REFRESHTRANSLIST` 74499–74514 |
//! | `features translation-reset` | `translation::{reset_language_file, Language}` | `GUITRANSLATOR` Reset 74660–74669 |
//! | `features translation-refresh` | `translation::{refresh_texts, RefreshTextsReport, GameLanguage}` | `REFRESHTEXTS` 44653–44668, `DOREFRESH` text pass 44559–44572 |
//! | `features regions-show` | `editors::{RegionDictionary, get_region, get_region_internal, get_region_num, RegionSet}` | `GETREGION` 47265–47273, `GETREGION_INTERNAL` 47290–47305, `GETREGIONNUM` 48245–48263 |
//! | `features pop-max-res` | `editors::{get_max_res, get_max_res_for_population, get_max_res_xml, RESIDENT_POPULATION_FILES}` | `GETMAXRES` 62962–62970, `$FRESIDENTS` 39102 |
//! | `features mods-anno` | `modmanager::{get_anno_mods, anno_mods, AnnoModsFilter}` | `GETANNOMODS` 60219–60234 |
//! | `features guid-scan` | `guid::{scan_double_guids, is_sep_mod, GuidField}` | `SCANDOUBLEGUIDS` 68018–68053, `ISSEPMOD` 63590–63615 |
//! | `features triggers-render` | `triggers::{create_trigger_document, TriggerState, TriggerTarget, TriggerNames}` | `OUTPUTTRIGGERS` 54791–54812, `MODCREATETRIGGER` 54782–54790 |
//! | `features guid-check` | `guid::{guid_check, load_used_guids, GuidCache, scan_double_guids}` + `modtool-mods::GuidRegistry` | `GUIDCHECK` 56219–56237, `GETUSEDGUIDS` 57429–57458, `GETUSEDGUIDSFROMCACHE` 57416–57428 |
//! | `features guid-release-preview` | `guid::{release_unused_guids, ReleaseRoots, load_used_guids}` | `RELEASEUNUSEDGUIDS` 47948–47996, `RELEASEUNUSEDGUIDS_XMLGET` 47921–47947 |
//! | `features costs` | `costs::{FarmFactoryCosts, StandaloneCosts, CostEditor, resolve_default_template, write_modop_costs}` | `XMLGETCOSTSFARMSFACTORIES` 51196–51256, `XML_GET_COSTS` 68856–68880, `CHECKCOSTS` 68826–68855 |
//!
//! Every path is explicit: no game install folders or ModTool directories are
//! guessed. Commands write only to explicit `--out` targets (plus the
//! `icons-scan --out <file>` JSON report), refuse outputs that contain an
//! input or lie inside the explicit `--app-dir` tree, and refuse to replace a
//! non-empty folder or existing file without `--overwrite`. Read-only previews
//! (`triggers-render` without `--out`, `costs --preview`,
//! `guid-release-preview`) never write files.
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fs;
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use modtool_anno::legacy_split::LocalSource;
use modtool_core::asset_xml::Document;
use modtool_core::path::SafeRelativePath;
use modtool_features::buildmenu::{
    BuildMenuLayout, ChainMode, get_prodchain_mode, menus_using, new_prodchain_load,
    production_chains_for_building,
};
use modtool_features::costs::{
    COST_SLOTS, CostEditor, CostWriteOptions, FarmFactoryCosts, MAINTENANCE_SLOTS,
    SPECIAL_INACTIVE_PRODUCT, inactive_amount, resolve_default_template, write_modop_costs,
};
use modtool_features::editors::{
    RESIDENT_POPULATION_FILES, RegionDictionary, RegionSet, get_max_res,
    get_max_res_for_population, get_max_res_xml, get_region, get_region_internal, get_region_num,
};
use modtool_features::export::{
    ExportTemplatesOptions, SplitAssetsOptions, SplitTemplateList, export_templates, split_assets,
    split_template_filter_path,
};
use modtool_features::guid::{
    CACHE_FILE_NAME, GUID_MAX, GUID_MIN, GuidCache, ReleaseRoots, UsedGuidsSource,
    VALID_GUID_MAX_EXCLUSIVE, guid_check, load_used_guids, release_unused_guids, scan_double_guids,
};
use modtool_features::history::{AssetOrigin, HISTORY_MAX, asset_origin, parse_workspace};
use modtool_features::icons::{
    AssetLookups, IconLibrary, IconLibraryLookups, IconScanLayout, IconScanReport, ScanListSource,
    generate_icon_library, icon_category, sanitize_component, scan_object_io,
};
use modtool_features::modmanager::{
    AnnoModsFilter, CompatibilityList, ModEntry, ModManagerLists, ModTypeInfo, anno_mods,
    get_anno_mods, list_icon, mod_find, mod_read_tag, refresh_modman_lists, sorter,
};
use modtool_features::settings::{AppPaths, Settings};
use modtool_features::translation::{
    GameLanguage, GameTextDictionary, GuiTranslations, LEGACY_TRANSLATION_SEED, Language,
    create_language_xml, local_translation_path, refresh_texts, reset_language_file,
};
use modtool_features::triggers::{
    TriggerCreateOptions, TriggerMode, TriggerNames, TriggerOutputKind, TriggerOutputOptions,
    TriggerRole, TriggerState, TriggerTarget, create_trigger_document,
};
use modtool_mods::{Guid, GuidRegistry};
use serde_json::{Value, json};

use crate::cli::{
    FeaturesArgs, FeaturesCommand, ModsAnnoArgs, PopMaxResArgs, RegionsShowArgs, SplitAssetsArgs,
    TranslationRefreshArgs, TriggersRenderArgs,
};
use crate::support::output::{one_line, write_output};

mod assets;
mod editor;
mod guids;
mod icons;
mod mods;
mod shared;
mod translation;

use shared::*;

pub(crate) fn run(args: &FeaturesArgs) -> Result<()> {
    match &args.command {
        FeaturesCommand::SplitAssets(args) => assets::split(args),
        FeaturesCommand::ExportTemplates {
            templates,
            out,
            texts,
            overwrite,
            dry_run,
            json,
        } => assets::templates(templates, out, texts, *overwrite, *dry_run, *json),
        FeaturesCommand::IconsScan {
            app_dir,
            editor_files,
            modgraphics,
            folders,
            unsupported,
            out,
            overwrite,
            json,
        } => icons::icons_scan(
            app_dir,
            editor_files,
            modgraphics,
            folders,
            unsupported,
            out,
            *overwrite,
            *json,
        ),
        FeaturesCommand::IconsLibrary {
            app_dir,
            icons,
            t_all,
            scan_folders,
            unsupported,
            texts,
            gui_trans,
            out,
            overwrite,
            dry_run,
            json,
        } => icons::icons_library(
            app_dir,
            icons,
            t_all,
            scan_folders,
            unsupported,
            texts,
            gui_trans,
            out,
            *overwrite,
            *dry_run,
            *json,
        ),
        FeaturesCommand::ModsList {
            anno_dir,
            root,
            mode,
            modtool_first,
            find_guid,
            json,
        } => mods::mods_list(anno_dir, root, *mode, *modtool_first, find_guid, *json),
        FeaturesCommand::SettingsShow { app_dir, json } => editor::settings_show(app_dir, *json),
        FeaturesCommand::HistoryParse {
            file,
            capacity,
            json,
        } => editor::history_parse(file, capacity, *json),
        FeaturesCommand::AssetsOrigin {
            guid,
            mod_file,
            json,
        } => assets::assets_origin(guid, *mod_file, *json),
        FeaturesCommand::BuildmenuUsing {
            guid,
            app_dir,
            json,
        } => editor::buildmenu_using(guid, app_dir, *json),
        FeaturesCommand::BuildmenuProdchain {
            guid,
            app_dir,
            json,
        } => editor::buildmenu_prodchain(guid, app_dir, *json),
        FeaturesCommand::TranslationCreate {
            out,
            app_dir,
            seed,
            overwrite,
            json,
        } => translation::translation_create(out, app_dir, seed, *overwrite, *json),
        FeaturesCommand::TranslationRows { file, json } => {
            translation::translation_rows(file, *json)
        }
        FeaturesCommand::GuidScan { root, json } => guids::guid_scan(root, *json),
        FeaturesCommand::TriggersRender(args) => editor::triggers_render(args),
        FeaturesCommand::GuidCheck {
            paths,
            mods_dirs,
            guids,
            cache,
            docklands_texts,
            base_guid,
            json,
        } => guids::check(
            paths,
            mods_dirs,
            guids,
            cache,
            docklands_texts,
            *base_guid,
            *json,
        ),
        FeaturesCommand::Costs {
            file,
            resolve,
            templates_dir,
            preview,
            json,
        } => assets::costs(file, resolve, templates_dir, *preview, *json),
        FeaturesCommand::GuidReleasePreview {
            cache,
            modtool_xml_dir,
            game_mods_dir,
            target_mods_dir,
            target_prefix,
            docklands_texts,
            base_guid,
            json,
        } => guids::guid_release_preview(
            cache,
            modtool_xml_dir,
            game_mods_dir,
            target_mods_dir,
            target_prefix,
            docklands_texts,
            *base_guid,
            *json,
        ),
        FeaturesCommand::TranslationReset {
            out,
            seed,
            app_dir,
            lang,
            overwrite,
            json,
        } => translation::translation_reset(out, seed, app_dir, lang, *overwrite, *json),
        FeaturesCommand::TranslationRefresh(args) => translation::translation_refresh(args),
        FeaturesCommand::RegionsShow(args) => assets::regions_show(args),
        FeaturesCommand::PopMaxRes(args) => editor::pop_max_res(args),
        FeaturesCommand::ModsAnno(args) => mods::mods_anno(args),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lexical_path_helpers_normalise_and_detect_containment() {
        let base = absolute_lexical(Path::new("a/b/../c"));
        assert!(base.ends_with("a/c"));
        assert!(is_within(&base, &base.join("out")));
        assert!(is_within(&base, &base));
        assert!(!is_within(&base, &base.with_file_name("other")));
        assert!(!is_within(&base.join("out"), &base));
        let root = absolute_lexical(Path::new("/"));
        assert!(is_within(&root, &base));
    }

    #[test]
    fn outside_inputs_guard_rejects_input_tree_writes() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("source");
        fs::create_dir_all(&source).unwrap();
        let input = source.join("assets.xml");
        fs::write(&input, b"<Assets/>").unwrap();
        // Writing a folder that contains the input is refused.
        assert!(ensure_outside_inputs(&source, &[input.as_path()], None).is_err());
        // Writing inside the explicit --app-dir input tree is refused.
        assert!(
            ensure_outside_inputs(&source.join("Assets"), &[input.as_path()], Some(&source))
                .is_err()
        );
        // A sibling output folder is fine.
        assert!(
            ensure_outside_inputs(&temp.path().join("out/Assets"), &[input.as_path()], None)
                .is_ok()
        );
        assert!(
            ensure_outside_inputs(
                &temp.path().join("out/Assets"),
                &[input.as_path()],
                Some(&source)
            )
            .is_ok()
        );
    }
}
