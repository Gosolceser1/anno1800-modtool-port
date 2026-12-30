use std::fs;
use std::path::{Path, PathBuf};

use modtool_formats::game::{
    archive_load_order, archive_rank, discover_latest, discover_newest_versions,
};
use tempfile::tempdir;

fn game_maindata() -> Option<PathBuf> {
    let path = Path::new(r"C:\Program Files (x86)\Steam\steamapps\common\Anno 1800\maindata");
    path.is_dir().then_some(path.to_path_buf())
}

#[test]
fn archive_rank_matches_the_recovered_load_order() {
    assert_eq!(archive_rank("data0.rda"), Some((0, 0)));
    assert_eq!(archive_rank("data33.rda"), Some((0, 33)));
    assert_eq!(archive_rank("DATA7.RDA"), Some((0, 7)));
    assert_eq!(archive_rank("de_de0.rda"), Some((1, 0)));
    assert_eq!(archive_rank("en_us0.rda"), Some((1, 1)));
    assert_eq!(archive_rank("fr_fr0.rda"), Some((1, 2)));
    assert_eq!(archive_rank("ru_ru0.rda"), Some((1, 3)));
    assert_eq!(archive_rank("benchmark.rda"), None);
    assert_eq!(archive_rank("dataX.rda"), None);
    assert_eq!(archive_rank("random.rda"), None);
}

#[test]
fn later_archive_wins_when_a_path_appears_in_two_archives() {
    let Some(root) = fixture_root() else {
        eprintln!("skipping archive-order fixture test: ModTool 5.5 distribution not present");
        return;
    };
    let temp = tempdir().unwrap();
    let maindata = temp.path().join("maindata");
    fs::create_dir_all(&maindata).unwrap();
    // Two real RDA v2.2 fixtures, renamed into the retail archive stack.
    // Both contain `gamedata.data`; data1.rda must win even though it is
    // copied second alphabetically as well.
    fs::copy(
        root.join("res/Sessions/Africa/Africa.a7t"),
        maindata.join("data0.rda"),
    )
    .unwrap();
    fs::copy(
        root.join("res/Sessions/Arctic/Arctic.a7t"),
        maindata.join("data1.rda"),
    )
    .unwrap();
    fs::copy(
        root.join("res/Sessions/Africa/Africa.a7t"),
        maindata.join("benchmark.rda"),
    )
    .unwrap();
    assert_eq!(archive_load_order(&maindata).unwrap().len(), 2);
    let latest = discover_latest(&maindata).unwrap();
    let gamedata = latest
        .iter()
        .find(|entry| entry.path == "gamedata.data")
        .unwrap();
    assert_eq!(gamedata.archive, "data1.rda");
    assert_eq!(gamedata.archive_index, 1);
    assert_ne!(gamedata.size, 38_986_837); // Arctic's payload, not Africa's
}

#[test]
fn retail_latest_resolution_finds_current_boot_documents() {
    let Some(maindata) = game_maindata() else {
        eprintln!("skipping retail archive-order test: retail game install not present");
        return;
    };
    let order = archive_load_order(&maindata).unwrap();
    assert_eq!(order.len(), 38);
    assert_eq!(order[0].file_name().unwrap().to_str().unwrap(), "data0.rda");
    assert_eq!(
        order[33].file_name().unwrap().to_str().unwrap(),
        "data33.rda"
    );
    assert_eq!(
        order[37].file_name().unwrap().to_str().unwrap(),
        "ru_ru0.rda"
    );
    let latest = discover_latest(&maindata).unwrap();
    let find = |path: &str| latest.iter().find(|entry| entry.path == path).unwrap();

    let assets = find("data/config/export/main/asset/assets.xml");
    assert_eq!(assets.archive, "data33.rda");
    assert_eq!(assets.archive_index, 33);
    assert_eq!(assets.size, 289_292_488);
    assert_eq!(assets.offset, 306_648);
    let properties = find("data/config/export/main/asset/properties.xml");
    assert_eq!(properties.archive, "data31.rda");
    assert_eq!(properties.size, 629_867);
    assert_eq!(properties.offset, 292_747_482);
    let templates = find("data/config/export/main/asset/templates.xml");
    assert_eq!(templates.archive, "data27.rda");
    assert_eq!(templates.size, 1_446_449);
    assert_eq!(templates.offset, 288_852_439);
    // A game update deleted this icon; RDAExtract.exe still extracts it.
    let icon = "data/ui/2kimages/main/icons/icon_resource_worker_1.dds";
    assert!(latest.iter().all(|entry| entry.path != icon));
    let versions = discover_newest_versions(&maindata).unwrap();
    assert!(versions.iter().any(|entry| entry.path == icon));

    let texts = find("data/config/gui/texts_english.xml");
    assert_eq!(texts.archive, "data33.rda");
    assert_eq!(texts.size, 8_527_337);

    for (path, archive, size) in [
        (
            "data/eoy21/config/game/assets/scenario/config/export/main/asset/assets.xml",
            "data27.rda",
            913_720,
        ),
        (
            "data/dlc10/scenario02/config/game/assets/scenario/config/export/main/asset/assets.xml",
            "data33.rda",
            934_474,
        ),
        (
            "data/dlc11/scenario03/config/game/assets/scenario/config/export/main/asset/assets.xml",
            "data31.rda",
            892_959,
        ),
        (
            "data/dlc12/scenario04/config/game/assets/scenario/config/export/main/asset/assets.xml",
            "data27.rda",
            901_659,
        ),
    ] {
        let entry = find(path);
        assert_eq!(entry.archive, archive, "{path}");
        assert_eq!(entry.size, size, "{path}");
    }
}

fn fixture_root() -> Option<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ModTool_5.5/ModTool");
    root.is_dir().then_some(root)
}
