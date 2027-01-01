//! `doctor` command handler: report engine capabilities and optional
//! local-install detection.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};
use modtool_anno::catalog::CATALOG_SCHEMA_VERSION;
use serde_json::{Value, json};

use crate::cli::DoctorArgs;

pub(crate) fn run(args: &DoctorArgs) -> Result<()> {
    let game = args.game.as_deref().map(local_install_report).transpose()?;
    let report = json!({
        "tool": {
            "name": "modtool",
            "version": env!("CARGO_PKG_VERSION"),
            "phase": "phase-1-read-only",
        },
        "capabilities": {
            "rda": {
                "read_versions": ["2.2", "2.0"],
                "fixture_validated_versions": ["2.2"],
                "retail_validated_versions": ["2.2"],
                "write": false,
                "compression": "zlib",
                "obfuscation": "legacy-xor-lcg",
                "memory_resident": true,
            },
            "filedb": {
                "read_versions": [1, 2, 3],
                "fixture_validated_versions": [1, 2, 3],
                "write_versions": [1, 2, 3],
                "raw_hex_xml": true,
                "typed_interpreter": true,
                "internal_compression": true,
            },
            "xml": true,
            "assets": {
                "catalog": true,
                "split": true,
                "inheritance": true,
                "families": true,
                "catalog_schema_version": CATALOG_SCHEMA_VERSION,
            },
            "dds_to_png": true,
            "mods": {
                "compile_legacy": true,
                "install": true,
                "clone": true,
                "guid_registry": true,
                "modinfo": true,
                "guid_ranges_registry": true,
                "annomod_publication_checks": true,
                "semantic_minimal_diff": false,
            },
            "mod_compiler": true,
            "features": {
                "editors": true,
                "item": true,
                "docklands": true,
                "research": true,
                "worldmap": true,
                "settings": true,
                "costs": true,
                "guid": true,
                "history": true,
                "export": true,
                "triggers": true,
                "buildmenu": true,
                "translation": true,
                "icons": true,
                "modmanager": true,
            },
            "features_cli": {
                "split_assets": true,
                "export_templates": true,
                "mods_list": true,
                "settings_show": true,
                "history_parse": true,
                "assets_origin": true,
                "buildmenu_using": true,
                "buildmenu_prodchain": true,
                "translation_create": true,
                "translation_rows": true,
                "guid_scan": true,
                "triggers_render": true,
                "guid_check": true,
                "costs": true,
                "guid_release_preview": true,
                "translation_reset": true,
            },
            "gui": "native Win32 port in progress (crates/modtool-gui)",
        },
        "game": game,
    });
    if args.json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!(
            "modtool {} — Phase 1 read-only engine",
            env!("CARGO_PKG_VERSION")
        );
        println!("  RDA: v2.2 reader/extractor (v2.0 metadata parse also implemented; no fixture)");
        println!(
            "  FileDB: v1/v2/v3 inspect/write, raw hex XML, typed interpreter with InternalCompression"
        );
        println!("  DDS: pure-Rust BCn decode to PNG");
        println!("  Assets: catalog with BaseAssetGUID inheritance, split, query, show");
        println!(
            "  Mods: PACKMOD-style compile, safe install with backups, MODCLONE, modinfo.json (Anno 1800), GUID range registry checks"
        );
        println!(
            "  Features: editors (Farm/Factory/Item/Vehicle/Public/Docklands/Research/WorldMap), settings, costs, GUID, history, export, triggers, buildmenu, translation, icons, modmanager"
        );
        println!(
            "  Features CLI: split-assets (SPLITASSETS), export-templates (EXPORTTEMPLATES), mods-list (REFRESHMODMANLISTS/MODFIND), settings-show (AssetEditor.ini read-only)"
        );
        println!(
            "  Features CLI (extended): history-parse (workspace .wsp), assets-origin (ASSETTYPE), buildmenu-using (MENUSUSING/GETPRODCHAIN), buildmenu-prodchain (NEWPRODCHAIN_LOAD), translation-create/rows (CREATELANGXML/REFRESHTRANSLIST), translation-reset (GUITRANSLATOR Reset), guid-scan (SCANDOUBLEGUIDS), triggers-render (OUTPUTTRIGGERS preview), guid-check (GUIDCHECK/GETUSEDGUIDS/GuidCache), guid-release-preview (RELEASEUNUSEDGUIDS dry run), costs (XMLGETCOSTSFARMSFACTORIES/XML_GET_COSTS/COST_BT_RESTORE preview)"
        );
        println!(
            "  GUI: native Win32 1:1 AutoIt-parity port in progress (crates/modtool-gui, dashboard prototype rejected)"
        );
        if args.game.is_some() {
            println!("  game: {}", report["game"]);
        }
    }
    Ok(())
}

fn local_install_report(path: &Path) -> Result<Value> {
    let from_game = path.join("maindata");
    let maindata = if from_game.is_dir() {
        from_game
    } else if path.is_dir() {
        path.to_path_buf()
    } else {
        bail!(
            "game path does not exist or is not a directory: {}",
            path.display()
        );
    };
    let entries =
        fs::read_dir(&maindata).with_context(|| format!("cannot read {}", maindata.display()))?;
    let mut rdas = Vec::new();
    for entry in entries {
        let entry = entry?;
        let p = entry.path();
        let is_rda = p
            .extension()
            .and_then(|x| x.to_str())
            .is_some_and(|x| x.eq_ignore_ascii_case("rda"));
        if is_rda {
            rdas.push(
                p.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
            );
        }
    }
    rdas.sort_by_cached_key(|name| modtool_core::files::windows_order_key(name));
    Ok(json!({
        "game_root": path.display().to_string(),
        "maindata": maindata.display().to_string(),
        "rda_count": rdas.len(),
        "rda_files": rdas,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_install_report_lists_rda_files_in_windows_order() {
        let temp = tempfile::tempdir().unwrap();
        let names = [
            "-m.rda", "1.rda", "a.rda", "B1.rda", "b10.rda", "b9.rda", "k.rda", "_u.rda",
        ];
        for name in names {
            fs::write(temp.path().join(name), b"").unwrap();
        }
        let mut expected = names;
        expected.sort_by_cached_key(|name| modtool_core::files::windows_order_key(name));
        assert_eq!(expected, names, "test names are in Windows folder order");

        let report = local_install_report(temp.path()).unwrap();
        let actual: Vec<String> = report["rda_files"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_str().unwrap().to_owned())
            .collect();
        let expected: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
        assert_eq!(actual, expected);
    }
}
