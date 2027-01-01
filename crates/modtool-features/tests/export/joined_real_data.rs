use super::*;

// ---------------------------------------------------------------------------
// Unjoined and joined mods on the real game data
// ---------------------------------------------------------------------------

const GAME_ASSETS: &str = "data/config/export/main/asset/assets.xml";

/// The game's mod loader (`Which::Anno1800`) with one mod folder whose
/// `assets.xml` is replaced for every application to the real game file.
struct RealGameEngine {
    dir: tempfile::TempDir,
    list: PathBuf,
}

impl RealGameEngine {
    fn new() -> Self {
        let dir = tempfile::TempDir::new().unwrap();
        let folder = dir.path().join("_g2_fixture");
        let at = folder.join("data/config/export/main/asset");
        fs::create_dir_all(&at).unwrap();
        write_file(
            &folder.join("modinfo.json"),
            r#"{"ModID":"g2_fixture","Version":"1.0.0"}"#,
        );
        let list = at.join("assets.xml");
        Self { dir, list }
    }

    fn apply(&self, game: &[u8], mod_assets: &str) -> modtool_modloader::applied::Applied {
        fs::write(&self.list, mod_assets).unwrap();
        let installed = modtool_modloader::applied::installed_in(self.dir.path()).unwrap();
        assert_eq!(installed.mods.len(), 1);
        installed.applied(GAME_ASSETS, game).unwrap()
    }
}

fn product_fixture(temp: &tempfile::TempDir) -> ExportRequest {
    let app = test_app(temp);
    let layout = layout_for(&app, &temp.path().join("new_mods"));
    let rows = ["502037", "501959", "502004", "502023", "502233", "502018"]
        .map(|list| (list.to_owned(), String::new()));
    let lists = product_list_modops("1400002000", &rows);
    let save = save_with_asset_anchor(
        "1400002000",
        &asset_body("1400002000", "Product", "Test Product", "0"),
        "114341",
    )
    .replace("</ModOps>", &format!("{lists}</ModOps>"));
    ExportRequest::new(layout, LegacyEditor::Product, "Test Product", "1400002000")
        .with_save_xml(save)
}

fn farm_fixture(temp: &tempfile::TempDir) -> ExportRequest {
    let app = test_app(temp);
    let layout = layout_for(&app, &temp.path().join("new_mods"));
    let save = save_with_asset_anchor(
        "1400002100",
        &asset_body("1400002100", "FarmBuilding", "Test Farm", "0"),
        "100451",
    );
    ExportRequest::new(layout, LegacyEditor::Farm, "Test Farm", "1400002100")
        .with_region("Moderate")
        .with_save_xml(save)
}

fn item_fixture(temp: &tempfile::TempDir) -> ExportRequest {
    let app = test_app(temp);
    let layout = layout_for(&app, &temp.path().join("new_mods"));
    let mut pools = String::new();
    for pool in ["151049", "119970", "192956"] {
        pools.push_str(&format!(
            "  <ModOp Type=\"add\" GUID=\"{pool}\" Path=\"/Values/RewardPool/ItemsPool\">\n    <Item>\n      <ItemLink>1400002400</ItemLink>\n    </Item>\n  </ModOp>\n"
        ));
    }
    let save = save_with_asset_anchor(
        "1400002400",
        &asset_body("1400002400", "GuildhouseItem", "Test Item", "0"),
        "191388",
    )
    .replace("</ModOps>", &format!("{pools}</ModOps>"));
    ExportRequest::new(layout, LegacyEditor::Item, "Test Item", "1400002400").with_save_xml(save)
}

fn vehicle_fixture(temp: &tempfile::TempDir) -> ExportRequest {
    let app = test_app(temp);
    let layout = layout_for(&app, &temp.path().join("new_mods"));
    let save = save_with_asset(
        "1400001200",
        &asset_body("1400001200", "Ship", "Test Ship", "0"),
    );
    ExportRequest::new(layout, LegacyEditor::Vehicle, "Test Ship", "1400001200")
        .with_region("Moderate")
        .with_save_xml(save)
}

fn public_fixture(temp: &tempfile::TempDir) -> ExportRequest {
    let app = test_app(temp);
    let layout = layout_for(&app, &temp.path().join("new_mods"));
    let save = save_with_asset(
        "1400001100",
        &asset_body("1400001100", "PublicBuilding", "Test Public", "0"),
    );
    ExportRequest::new(layout, LegacyEditor::Public, "Test Public", "1400001100")
        .with_save_xml(save)
}

fn ops_in(text: &str) -> usize {
    modtool_mods::ModOpsDocument::parse(text)
        .expect("valid ModOps")
        .ops()
        .len()
}

/// Nothing of Anno 117 in the final text: no 117-only attribute or element and
/// no option word in a Path.
fn assert_nothing_of_117(text: &str, name: &str) {
    for word in ["Property=", "MaxRepeat=", "SkipParent=", "<ModValue"] {
        assert!(!text.contains(word), "{name}: contains {word}");
    }
    let document = modtool_mods::ModOpsDocument::parse(text).expect("valid ModOps");
    for op in document.ops() {
        if let Some(path) = &op.path {
            assert!(
                !path.contains('$') && !path.contains('#'),
                "{name}: option word in path {path:?}"
            );
        }
    }
}

/// Every editor's export fixture is applied to the real game file twice: once
/// with the rendered operations as they were and once with the mod `build_mod`
/// wrote (joined).  The game's loader gives the same bytes.
#[test]
fn joined_and_unjoined_mods_match_on_real_game_data_for_every_editor() {
    let Some(assets_xml) = std::env::var_os("MODTOOL_ASSETS_XML") else {
        eprintln!("SKIP: MODTOOL_ASSETS_XML is not set");
        return;
    };
    let game = fs::read(&assets_xml).expect("read real assets.xml");
    let engine = RealGameEngine::new();
    let started = std::time::Instant::now();

    let mut rows: Vec<String> = Vec::new();
    for (name, build) in [
        (
            "Product",
            (|temp: &tempfile::TempDir| product_fixture(temp))
                as fn(&tempfile::TempDir) -> ExportRequest,
        ),
        (
            "Farm",
            (|temp: &tempfile::TempDir| farm_fixture(temp))
                as fn(&tempfile::TempDir) -> ExportRequest,
        ),
        ("Factory", |temp: &tempfile::TempDir| factory_request(temp)),
        (
            "Item",
            (|temp: &tempfile::TempDir| item_fixture(temp))
                as fn(&tempfile::TempDir) -> ExportRequest,
        ),
        (
            "Vehicle",
            (|temp: &tempfile::TempDir| vehicle_fixture(temp))
                as fn(&tempfile::TempDir) -> ExportRequest,
        ),
        (
            "Public",
            (|temp: &tempfile::TempDir| public_fixture(temp))
                as fn(&tempfile::TempDir) -> ExportRequest,
        ),
    ] {
        let temp = tempfile::TempDir::new().unwrap();
        let request = build(&temp);
        let unjoined = render_export_outputs(&request).expect("render").assets_xml;
        let built = build_mod(&request).expect("build joined mod");
        let joined = fs::read_to_string(built.assets_xml_path()).expect("joined assets.xml");
        assert_eq!(built.assets_xml(), joined);
        assert!(
            modtool_mods::ModOpsDocument::parse(&joined)
                .unwrap()
                .is_valid(),
            "{name}: joined assets.xml is not valid"
        );
        assert_nothing_of_117(&unjoined, name);
        assert_nothing_of_117(&joined, name);

        let before = ops_in(&unjoined);
        let after = ops_in(&joined);
        let applied_unjoined = engine.apply(&game, &unjoined).bytes;
        let applied_joined = engine.apply(&game, &joined).bytes;
        assert_eq!(
            applied_joined, applied_unjoined,
            "{name}: joined mod gives another game"
        );
        assert_ne!(
            applied_joined, game,
            "{name}: fixture changes nothing in the real game"
        );
        rows.push(format!(
            "{name}: ops {before} -> {after} (lost {}), assets.xml {} -> {} bytes, game {} bytes equal",
            before.saturating_sub(after),
            unjoined.len(),
            joined.len(),
            applied_joined.len()
        ));
    }
    let elapsed = started.elapsed();
    for row in &rows {
        eprintln!("{row}");
    }
    eprintln!("real game fixtures: {:.2?}", elapsed);
}
