//! `assets` command handler: build and query asset catalogs, split `assets.xml`,
//! show raw asset XML and validate typed asset definitions.

use std::fs;

use anyhow::{Context, Result, anyhow, bail};
use modtool_anno::catalog::{
    AssetFamily, AssetQuery, CATALOG_SCHEMA_VERSION, asset_definition_nodes, build_catalog,
    build_catalog_from_document, family_for_template, find_asset_node_by_guid,
};
use modtool_anno::splitter::{SplitOptions, serialize_asset_xml, split_file};
use modtool_anno::typed::{AssetView, Severity};
use modtool_core::asset_xml::Document;
use serde_json::json;

use crate::cli::{AssetsArgs, AssetsCommand};
use crate::support::output::{one_line, write_output};

pub(crate) fn run(args: &AssetsArgs) -> Result<()> {
    match &args.command {
        AssetsCommand::Catalog {
            file,
            out,
            overwrite,
        } => {
            let bytes =
                fs::read(file).with_context(|| format!("cannot read {}", file.display()))?;
            let catalog = build_catalog(&bytes)
                .with_context(|| format!("cannot build catalog from {}", file.display()))?;
            let mut json = serde_json::to_vec_pretty(&catalog)?;
            json.push(b'\n');
            write_output(out, &json, *overwrite)
                .with_context(|| format!("cannot write catalog {}", out.display()))?;
            println!(
                "catalog: {} assets, {} effective templates ({} inherited, {} unresolved), {} duplicate GUID(s): {}",
                catalog.asset_count,
                catalog.effective_template_counts.len(),
                catalog.inherited_template_count,
                catalog.unresolved_template_count,
                catalog.duplicate_guids.len(),
                out.display()
            );
            for (template, count) in catalog
                .effective_template_counts
                .iter()
                .filter(|(template, _)| !template.is_empty())
                .take(12)
            {
                println!("  {count:>7}  {template}");
            }
        }
        AssetsCommand::Split {
            file,
            out,
            templates,
            guids,
            by_template,
            overwrite,
        } => {
            let options = SplitOptions {
                templates: templates.iter().cloned().collect(),
                guids: guids.iter().cloned().collect(),
                by_template: *by_template,
                overwrite: *overwrite,
            };
            let summary = split_file(file, out, &options)
                .with_context(|| format!("cannot split {}", file.display()))?;
            println!(
                "split: {} assets scanned, {} matched, {} files written, {} missing GUID",
                summary.asset_count,
                summary.matched_assets,
                summary.written_files,
                summary.skipped_missing_guid
            );
            println!("output: {}", out.display());
        }
        AssetsCommand::Query {
            catalog,
            guid,
            name,
            template,
            effective_template,
            family,
            search,
            limit,
            json,
        } => {
            let bytes =
                fs::read(catalog).with_context(|| format!("cannot read {}", catalog.display()))?;
            let catalog: modtool_anno::catalog::AssetCatalog = serde_json::from_slice(&bytes)
                .with_context(|| {
                    format!(
                        "cannot parse catalog {} (rebuild it with `modtool assets catalog`)",
                        catalog.display()
                    )
                })?;
            if catalog.schema_version != CATALOG_SCHEMA_VERSION {
                bail!(
                    "catalog schema {} is not supported (expected {}); rebuild it with `modtool assets catalog`",
                    catalog.schema_version,
                    CATALOG_SCHEMA_VERSION
                );
            }
            let family = match family.as_deref() {
                Some(value) => Some(
                    value
                        .parse::<AssetFamily>()
                        .map_err(|error| anyhow!("invalid --family: {error}"))?,
                ),
                None => None,
            };
            let query = AssetQuery {
                guid: guid.clone(),
                name_contains: name.clone(),
                template: template.clone(),
                effective_template: effective_template.clone(),
                family,
                search: search.clone(),
                limit: None,
            };
            let matched = catalog.query(&query);
            let returned = if *limit == 0 {
                matched.len()
            } else {
                matched.len().min(*limit)
            };
            let shown = &matched[..returned];
            if *json {
                let assets: Vec<_> = shown
                    .iter()
                    .map(|asset| {
                        json!({
                            "guid": asset.guid,
                            "name": asset.name,
                            "template": asset.template,
                            "effective_template": asset.effective_template,
                            "base_asset_guid": asset.base_asset_guid,
                            "family": asset.family().as_str(),
                        })
                    })
                    .collect();
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "schema_version": catalog.schema_version,
                        "matched": matched.len(),
                        "returned": returned,
                        "assets": assets,
                    }))?
                );
            } else {
                println!("GUID\tNAME\tTEMPLATE\tEFFECTIVE\tFAMILY\tBASE");
                for asset in shown {
                    println!(
                        "{}\t{}\t{}\t{}\t{}\t{}",
                        one_line(&asset.guid),
                        one_line(&asset.name),
                        one_line(&asset.template),
                        one_line(&asset.effective_template),
                        asset.family(),
                        one_line(asset.base_asset_guid.as_deref().unwrap_or("-"))
                    );
                }
                println!(
                    "showing {returned} of {} matched asset(s) ({} in catalog)",
                    matched.len(),
                    catalog.asset_count
                );
            }
        }
        AssetsCommand::Show {
            file,
            guid,
            out,
            overwrite,
            json,
        } => {
            let bytes =
                fs::read(file).with_context(|| format!("cannot read {}", file.display()))?;
            let document = Document::parse_bytes(&bytes)
                .with_context(|| format!("cannot parse {}", file.display()))?;
            let catalog = build_catalog_from_document(&document);
            let matches: Vec<_> = catalog.find_guids(guid).collect();
            let Some(record) = matches.first().copied() else {
                bail!(
                    "no asset definition with GUID {guid:?} in {}",
                    file.display()
                );
            };
            let node = find_asset_node_by_guid(&document, guid)
                .ok_or_else(|| anyhow!("asset definition {guid} has no parseable node"))?;
            let xml = serialize_asset_xml(&document, node)
                .with_context(|| format!("cannot serialize asset {guid}"))?;
            if let Some(out) = out {
                write_output(out, xml.as_bytes(), *overwrite)
                    .with_context(|| format!("cannot write {}", out.display()))?;
            }
            if *json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "guid": record.guid,
                        "name": record.name,
                        "template": record.template,
                        "effective_template": record.effective_template,
                        "base_asset_guid": record.base_asset_guid,
                        "family": record.family().as_str(),
                        "matched_definitions": matches.len(),
                        "raw_xml": xml,
                        "written": out.as_ref().map(|path| path.display().to_string()),
                    }))?
                );
            } else {
                println!("GUID: {}", record.guid);
                println!("Name: {}", record.name);
                println!("Declared template: {}", record.template);
                println!("Effective template: {}", record.effective_template);
                println!("Family: {}", record.family());
                if let Some(base) = &record.base_asset_guid {
                    println!("BaseAssetGUID: {base}");
                }
                if matches.len() > 1 {
                    println!(
                        "warning: {} definitions share this GUID; showing the first",
                        matches.len()
                    );
                }
                println!("--- raw XML ---");
                println!("{xml}");
                if let Some(out) = out {
                    println!("wrote {}", out.display());
                }
            }
        }
        AssetsCommand::Validate {
            file,
            guid,
            family,
            json,
        } => {
            let family_filter = match family.as_deref() {
                Some(value) => Some(
                    value
                        .parse::<AssetFamily>()
                        .map_err(|error| anyhow!("invalid --family: {error}"))?,
                ),
                None => None,
            };
            let bytes =
                fs::read(file).with_context(|| format!("cannot read {}", file.display()))?;
            let document = Document::parse_bytes(&bytes)
                .with_context(|| format!("cannot parse {}", file.display()))?;
            let catalog = build_catalog_from_document(&document);
            let nodes = match guid {
                Some(guid) => {
                    let node = find_asset_node_by_guid(&document, guid).ok_or_else(|| {
                        anyhow!(
                            "no asset definition with GUID {guid:?} in {}",
                            file.display()
                        )
                    })?;
                    vec![node]
                }
                None => asset_definition_nodes(&document),
            };
            let mut checked = 0usize;
            let mut with_diagnostics = 0usize;
            let mut error_count = 0usize;
            let mut warning_count = 0usize;
            let mut rows = Vec::new();
            for node in nodes {
                let view = AssetView::new(&document, node, Some(&catalog))?;
                if let Some(filter) = family_filter
                    && family_for_template(&view.effective_template()) != filter
                {
                    continue;
                }
                let report = view.validate();
                checked += 1;
                if !report.diagnostics.is_empty() {
                    with_diagnostics += 1;
                }
                for diagnostic in &report.diagnostics {
                    match diagnostic.severity {
                        Severity::Error => error_count += 1,
                        Severity::Warning => warning_count += 1,
                    }
                    rows.push(json!({
                        "guid": report.guid,
                        "name": report.name,
                        "declared_template": report.declared_template,
                        "effective_template": report.effective_template,
                        "family": report.family.as_str(),
                        "severity": match diagnostic.severity {
                            Severity::Error => "error",
                            Severity::Warning => "warning",
                        },
                        "code": serde_json::to_value(diagnostic.code)?,
                        "path": diagnostic.path.as_ref().map(ToString::to_string),
                        "message": diagnostic.message,
                    }));
                }
            }
            if *json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "assets_checked": checked,
                        "assets_with_diagnostics": with_diagnostics,
                        "errors": error_count,
                        "warnings": warning_count,
                        "diagnostics": rows,
                    }))?
                );
            } else {
                println!(
                    "validated {checked} asset(s): {error_count} error(s), {warning_count} warning(s) in {with_diagnostics} asset(s)"
                );
                for row in rows.iter().take(60) {
                    let path = row["path"]
                        .as_str()
                        .map(|path| format!(" at {path}"))
                        .unwrap_or_default();
                    println!(
                        "  [{}] {} {} ({}){path}: {}",
                        row["severity"].as_str().unwrap_or("?"),
                        row["code"].as_str().unwrap_or("?"),
                        row["guid"].as_str().unwrap_or(""),
                        row["name"].as_str().unwrap_or(""),
                        row["message"].as_str().unwrap_or("")
                    );
                }
                if rows.len() > 60 {
                    println!(
                        "  ... {} more diagnostic(s); use --json for all",
                        rows.len() - 60
                    );
                }
            }
        }
    }
    Ok(())
}
