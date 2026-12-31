//! Seconds of the long steps of the first start. Set `MODTOOL_SPEED_HOME` to the folder of a
//! finished setup; it is only read and its files must come out again.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use modtool_anno::cache::{CacheBuilder, CacheLayout};
use modtool_anno::legacy_split::{
    LegacySplitOptions, LocalSource, ModToolTargets, OverwritePolicy, run_legacy_split,
};
use modtool_anno::progress;

fn files(folder: &Path, found: &mut BTreeMap<String, PathBuf>, prefix: &str) {
    for entry in fs::read_dir(folder).unwrap().flatten() {
        let name = format!("{prefix}{}", entry.file_name().display());
        match entry.path() {
            path if path.is_dir() => files(&path, found, &format!("{name}/")),
            path => drop(found.insert(name, path)),
        }
    }
}

#[test]
#[ignore = "needs the files of an installed game"]
fn speed_of_the_split() {
    let home = PathBuf::from(std::env::var("MODTOOL_SPEED_HOME").unwrap());
    let xml = |name: &str| home.join("source_xml").join(name);
    let temp = tempfile::tempdir().unwrap();
    let out = temp.path().join("_tAll");
    let mut options = LegacySplitOptions::new(
        LocalSource {
            assets: xml("assets.xml"),
            templates: xml("templates.xml"),
            properties: xml("properties.xml"),
            texts: Some(xml("texts_english.xml")),
        },
        &out,
    );
    options.fix = true;
    options.overwrite = OverwritePolicy::ReplaceOutputRoot;
    options.modtool = Some(ModToolTargets {
        sibling_root: temp.path().to_owned(),
        collection_path: None,
    });
    let start = Instant::now();
    let last = Arc::new(Mutex::new(String::new()));
    let listener = move |step: progress::Progress| {
        let step = match step.message.ends_with("...") {
            true => step.message,
            false => "Dependencies".to_owned(),
        };
        let mut last = last.lock().unwrap();
        if *last != step {
            println!("{:8.2?} {step}", start.elapsed());
            *last = step;
        }
    };
    progress::with_listener(listener, || run_legacy_split(&options)).unwrap();
    println!("{:8.2?} done", start.elapsed());

    let (mut new, mut old) = (BTreeMap::new(), BTreeMap::new());
    files(&out, &mut new, "");
    files(&home.join("EditorFiles/_tAll"), &mut old, "");
    old.retain(|name, _| name.ends_with(".xml") && !name.contains("_MOD]"));
    let missing: Vec<_> = old.keys().filter(|name| !new.contains_key(*name)).collect();
    let extra: Vec<_> = new.keys().filter(|name| !old.contains_key(*name)).collect();
    let differ: Vec<_> = new
        .iter()
        .filter(|(name, path)| {
            old.get(*name)
                .is_some_and(|old| fs::read(old).unwrap() != fs::read(path).unwrap())
        })
        .map(|(name, _)| name)
        .collect();
    println!(
        "{} files, missing {missing:?}, extra {extra:?}, differ {differ:?}",
        new.len()
    );
}

/// Writes the caches to the folder `MODTOOL_SPEED_OUT`, to compare them with those of another build.
/// `MODTOOL_SPEED_ORIGINAL` is the folder of the original with `res` and `bin`.
#[test]
#[ignore = "needs the files of an installed game"]
fn speed_of_the_caches() {
    let home = PathBuf::from(std::env::var("MODTOOL_SPEED_HOME").unwrap());
    let out = PathBuf::from(std::env::var("MODTOOL_SPEED_OUT").unwrap());
    let mut layout = CacheLayout::from_app_root(&home);
    let original = PathBuf::from(std::env::var("MODTOOL_SPEED_ORIGINAL").unwrap());
    layout.res_dir = original.join("res");
    layout.include_texts_path = Some(original.join("bin/include_texts.txt"));
    layout.cache_out_dir = out.join("Temp");
    layout.collection_path = out.join("collection.xml");
    layout.temp_dir = out.join("no_mods");
    layout.new_mods_dir = out.join("no_mods");
    layout.modgraphics_dir = out.join("modgraphics");
    let start = Instant::now();
    let last = Arc::new(Mutex::new(String::new()));
    let listener = move |step: progress::Progress| {
        let mut last = last.lock().unwrap();
        if *last != step.message {
            println!("{:8.2?} {}", start.elapsed(), step.message);
            *last = step.message;
        }
    };
    let mut build =
        progress::with_listener(listener, || CacheBuilder::new(layout).build()).unwrap();
    println!("{:8.2?} built", start.elapsed());
    // The build menu goes below the editor files; the others are read only.
    build.layout.editor_files_dir = out.join("EditorFiles");
    build.write().unwrap();
    println!("{:8.2?} written", start.elapsed());
}
