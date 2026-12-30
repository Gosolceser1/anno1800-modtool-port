use super::*;

// ---------------------------------------------------------------------------
// Real data: live retail extraction under target/retail-current
// ---------------------------------------------------------------------------

fn retail_current_root() -> Option<PathBuf> {
    let root = workspace_root().join("target").join("retail-current");
    let assets = root.join("data33/data/config/export/main/asset/assets.xml");
    let texts = root.join("data33/data/config/gui/texts_english.xml");
    (assets.is_file() && texts.is_file()).then_some(root)
}

/// Extract one `<Asset>...</Asset>` definition from the raw assets.xml text.
/// Nested scalar `<Asset>guid</Asset>` references are handled by depth counting.
fn extract_asset_definition(xml: &str, guid: &str) -> Option<String> {
    let marker = format!("<GUID>{guid}</GUID>");
    let guid_pos = xml.find(&marker)?;
    let start = xml[..guid_pos].rfind("<Asset>")?;
    let mut depth = 0usize;
    let mut pos = start;
    loop {
        let open = xml[pos..].find("<Asset>").map(|offset| pos + offset);
        let close = xml[pos..].find("</Asset>").map(|offset| pos + offset);
        match (open, close) {
            (Some(open), Some(close)) if open < close => {
                depth += 1;
                pos = open + "<Asset>".len();
            }
            (_, Some(close)) => {
                depth = depth.checked_sub(1)?;
                pos = close + "</Asset>".len();
                if depth == 0 {
                    return Some(xml[start..pos].to_owned());
                }
            }
            _ => return None,
        }
    }
}

/// A small real-data slice of the live retail extraction (12 assets across the
/// Product, Farm, Factory, Item, Ship, Public, Skin and ConstructionCategory
/// families).
const REAL_SLICE_GUIDS: [&str; 12] = [
    "1010017", // Product Money (Standard/ID ProductMoney)
    "1010192", // Product Grain
    "1010196", // Product Timber (Standard/ID ProductTimber)
    "1010231", // Product Cement (input of the concrete factory)
    "1010232", // Product Saltpetre
    "1010262", // FarmBuilding Grain Farm (outputs Grain)
    "1010280", // FactoryBuilding7 Concrete Factory (inputs Cement + Steel)
    "1010358", // PublicServiceBuilding Pub
    "101321",  // TradeShip Tourism Ship
    "190705",  // GuildhouseItem Henri Zanchi (Rarity Legendary)
    "500952",  // ConstructionCategory (goes to the build menu)
    "5226",    // Skin (SkinName 5232 / SkinDescription 5233)
];

#[test]
fn real_retail_slice_builds_caches_from_live_assets_and_texts() {
    let Some(retail) = retail_current_root() else {
        eprintln!("skipping real retail slice test: target/retail-current not present");
        return;
    };
    let dist = dist_root();
    if !dist.join("res/templateGroups.xml").is_file() {
        eprintln!("skipping real retail slice test: bundled ModTool_5.5/ModTool/res not present");
        return;
    }
    let assets_path = retail.join("data33/data/config/export/main/asset/assets.xml");
    let gui_dir = retail.join("data33/data/config/gui");
    let assets_xml = fs::read_to_string(&assets_path).expect("read live assets.xml");

    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    create_app_tree(root);
    for relative in [
        "res/templateGroups.xml",
        "res/unsupported.guid",
        "res/used_templates.txt",
        "bin/include_texts.txt",
    ] {
        let source = dist.join(relative);
        if source.is_file() {
            let destination = root.join(relative);
            fs::create_dir_all(destination.parent().unwrap()).unwrap();
            fs::copy(&source, destination).unwrap();
        }
    }
    for guid in REAL_SLICE_GUIDS {
        let block = extract_asset_definition(&assets_xml, guid)
            .unwrap_or_else(|| panic!("live asset {guid} not found"));
        write_wrapper(root, &format!("{guid} [Real].xml"), guid, &block);
    }
    let mut layout = CacheLayout::from_app_root(root);
    layout.source_xml_dir = gui_dir;
    layout.include_texts_path = Some(root.join("bin/include_texts.txt"));
    let build = CacheBuilder::new(layout)
        .language("english")
        .build()
        .expect("real slice build");
    let cache = &build.cache;

    let sorted_guids: Vec<&str> = {
        let mut guids: Vec<&str> = REAL_SLICE_GUIDS.to_vec();
        guids.sort_unstable();
        guids
    };
    assert_eq!(cache.guids_cache, sorted_guids);

    // Factory inputs/outputs from the real Concrete Factory and Grain Farm.
    assert_eq!(
        cache.in_cache_dict.entries(),
        &[("1010280".to_owned(), "1010231;1010219".to_owned())]
    );
    assert_eq!(
        cache.out_cache_dict.entries(),
        &[
            ("1010192".to_owned(), "1010262".to_owned()),
            ("1010202".to_owned(), "1010280".to_owned()),
        ]
    );
    assert_eq!(
        cache.in_cache,
        [
            "1010280->1010231;1010219",
            "Concrete Factory braucht Cement; Steel",
        ]
    );
    assert_eq!(
        cache.out_cache,
        [
            "1010192->1010262",
            "Grain wird produziert von Grain Farm",
            "1010202->1010280",
            "Reinforced Concrete wird produziert von Concrete Factory",
        ]
    );

    // AssociatedRegions / AssociatedRegion lines.
    assert_eq!(
        cache.regions_cache,
        [
            "1010192->Moderate",
            "1010196->Moderate;Colony01;Arctic",
            "1010231->Moderate",
            "1010232->Moderate",
            "1010262->Moderate",
            "1010280->Moderate",
            "1010358->Moderate",
        ]
    );

    // Rarity and the Object/Variations/Item/Filename model cache.
    assert_eq!(cache.rarity, ["190705->Legendary"]);
    assert_eq!(
        cache.models_cache,
        [
            "1010262->Grain Farm",
            "1010280->Concrete Factory",
            "1010358->Pub",
            "101321->Tourism Ship",
        ]
    );
    assert_eq!(
        cache.models_cfg_cache,
        [
            "1010262->data/graphics/buildings/production/agriculture_01/agriculture_01.cfg",
            "1010280->data/graphics/buildings/production/factory_01/factory_01.cfg",
            "1010358->data/graphics/buildings/public/service_01/service_01.cfg",
            "101321->data/graphics/vehicle/tourism_ship_02/tourism_ship_02.cfg",
        ]
    );

    // Icon paths use the caller's app root and the modgraphics directory.
    assert_eq!(cache.icon_cache.len(), REAL_SLICE_GUIDS.len());
    assert!(cache.icon_cache[0].starts_with("1010017->"));
    assert!(cache.icon_cache[0].ends_with("icon_resource_money_4.png"));
    assert!(
        cache
            .icon_cache
            .iter()
            .any(|line| line.starts_with("1010280->")
                && line.contains("\\modgraphics\\")
                && line.ends_with(".png"))
    );

    // Skin text lines are added during integrate, before the filtered game
    // texts appended by cleanLanguage.
    assert_eq!(cache.text_cache[0], "5226->Old Trade Union");
    assert_eq!(
        cache.text_cache[1],
        "5233->Home to the early forerunner of a labour movement now far more widespread."
    );
    let kept = &cache.text_original_cache;
    for expected in [
        "1010017->Coins",
        "1010196->Timber",
        "1010280->Concrete Factory",
        "190705->Henri Zanchi, Man of Steel",
        "5232->Old Trade Union",
        "5233->Home to the early forerunner of a labour movement now far more widespread.",
        "12587->Zanchi invented the steel process, so perhaps he has every right to be as ruthless and proud as he appears.",
        "11742->Sliced tree.",
        "11707->Construction Material",
        "11702->Resource",
    ] {
        assert!(
            kept.iter().any(|line| line == expected),
            "expected kept text line {expected:?}"
        );
    }
    // The first game text (GUID 24921) is unrelated to the collection and the
    // include list, so cleanLanguage drops it.
    assert!(!kept.iter().any(|line| line.starts_with("24921->")));

    // Collection + build menu .
    let collection = build.collection.as_ref().unwrap();
    assert_eq!(collection.modop_count, REAL_SLICE_GUIDS.len());
    assert_eq!(collection.menu_modop_count, 1);
    assert!(
        !build
            .log
            .diagnostics
            .iter()
            .any(|d| d.level != modtool_anno::cache::DiagnosticLevel::Info),
        "unexpected warnings: {:?}",
        build.log.diagnostics
    );
}
