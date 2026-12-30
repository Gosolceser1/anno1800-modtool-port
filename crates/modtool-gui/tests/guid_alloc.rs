//! Registered creator GUID range allocation for editor clones (`--creator`
//! plus `--guid-registry`, updated Anno Mod Loader / `anno-mods/GuidRanges`).

use std::fs;
use std::path::{Path, PathBuf};

use modtool_gui::data::guid_allocator::guid_allocator_from_options;
use modtool_gui::data::guid_allocator::{
    GuidAllocator, free_guid, free_guid_with, free_guid_with_extra,
};
use modtool_gui::data::loader::{LoadedCatalog, load_assets_file};
use modtool_gui::program::app::LaunchOptions;

fn registry_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../_research/guid-ranges/1800-guids.md")
}

fn tiny_catalog(dir: &Path, guids: &[&str]) -> LoadedCatalog {
    let mut assets = String::new();
    for guid in guids {
        assets.push_str(&format!(
            "<Asset><Template>Product</Template><Values><Standard><GUID>{guid}</GUID><Name>asset {guid}</Name></Standard><Product><BasePrice>1</BasePrice></Product></Values></Asset>\n"
        ));
    }
    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<AssetList><Assets>\n{assets}</Assets></AssetList>\n"
    );
    let path = dir.join("assets.xml");
    fs::write(&path, xml).unwrap();
    load_assets_file(&path, &mut |_| {}).expect("tiny catalog loads")
}

#[test]
fn allocator_uses_creator_range_and_skips_used_guids() {
    let registry = registry_path();
    if !registry.is_file() {
        eprintln!("SKIP: GUID range snapshot missing");
        return;
    }
    let temp = tempfile::tempdir().unwrap();
    let loaded = tiny_catalog(temp.path(), &["2000100000", "1010253"]);

    let allocator = GuidAllocator::load(&registry, "Vadim").expect("Vadim has a registered range");
    assert_eq!(allocator.owner(), "Vadim");
    // Legacy allocation is unchanged when no allocator is configured.
    assert_eq!(free_guid(&loaded), "1400000000");
    assert_eq!(free_guid_with(&loaded, None), "1400000000");
    // Registered range: 2000100000 is taken by the catalog, so the next free
    // GUID is 2000100001; extra_used reserves a companion GUID.
    assert_eq!(free_guid_with(&loaded, Some(&allocator)), "2000100001");
    assert_eq!(
        free_guid_with_extra(&loaded, Some(&allocator), &[2_000_100_001]),
        "2000100002"
    );
    // Exhausting the creator range falls back to the legacy allocator.
    let full: Vec<String> = (2_000_100_000u32..=2_000_100_999)
        .map(|g| g.to_string())
        .collect();
    let refs: Vec<&str> = full.iter().map(String::as_str).collect();
    let loaded = tiny_catalog(temp.path(), &refs);
    assert_eq!(free_guid_with(&loaded, Some(&allocator)), "1400000000");

    // Unknown creator and empty creator are rejected.
    assert!(GuidAllocator::load(&registry, "Nobody").is_err());
    assert!(GuidAllocator::load(&registry, "  ").is_err());
}

#[test]
fn launch_options_require_creator_and_registry_together() {
    let registry = registry_path();
    let mut opts = LaunchOptions::default();
    assert!(guid_allocator_from_options(&opts).unwrap().is_none());

    opts.creator = Some("Vadim".to_owned());
    let error = guid_allocator_from_options(&opts).unwrap_err();
    assert!(error.contains("--guid-registry"), "{error}");

    opts.creator = None;
    opts.guid_registry = Some(registry.clone());
    let error = guid_allocator_from_options(&opts).unwrap_err();
    assert!(error.contains("--creator"), "{error}");

    if !registry.is_file() {
        return;
    }
    opts.creator = Some("Vadim".to_owned());
    let allocator = guid_allocator_from_options(&opts)
        .expect("valid options")
        .expect("allocator present");
    assert_eq!(allocator.owner(), "Vadim");

    opts.creator = Some("Nobody".to_owned());
    assert!(guid_allocator_from_options(&opts).is_err());
    opts.creator = None;
    opts.guid_registry = None;
    assert!(guid_allocator_from_options(&opts).unwrap().is_none());
}
