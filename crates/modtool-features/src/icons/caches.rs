//! The dictionaries in the files of `Temp`.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;
use std::{fs, io};

use modtool_anno::progress::parallel;
use modtool_core::autoit::autoit_int;

use super::dictionaries::{IconLibrary, OrderedMap};
use crate::modmanager::CompatibilityList;

impl IconLibrary {
    /// The dictionaries from the cache files (44356-44528). A missing file is
    /// an empty dictionary. GUIDs of parts of the game that the user does not
    /// own are left out. The windows of the program share one copy; the files
    /// are read again only when they changed.
    pub fn load_modtool_caches(app_dir: &Path, compatibility: &CompatibilityList) -> Self {
        let temp = app_dir.join("Temp");
        let stamps = cache_stamps(&temp);
        let mut shared = SHARED.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(known) = shared.as_ref()
            && known.app_dir == app_dir
            && known.stamps == stamps
            && known.compatibility == *compatibility
        {
            return known.library.clone();
        }
        let library = Self::read_modtool_caches(app_dir, compatibility);
        *shared = Some(SharedCaches {
            app_dir: app_dir.to_path_buf(),
            stamps,
            compatibility: compatibility.clone(),
            library: library.clone(),
        });
        library
    }

    /// Change the dictionaries of the running program and the cache files
    /// (`CACHEFILES` 61324 writes them when the program ends).
    pub fn change_modtool_caches(
        app_dir: &Path,
        compatibility: &CompatibilityList,
        change: impl FnOnce(&mut Self),
    ) -> io::Result<()> {
        let mut library = Self::load_modtool_caches(app_dir, compatibility);
        let old = library.clone();
        change(&mut library);
        let temp = app_dir.join("Temp");
        fs::create_dir_all(&temp)?;
        let write = |name: &str, lines: String| fs::write(temp.join(name), lines);
        if library.regions != old.regions {
            write("regions.cache", cache_text(texts(&library.regions)))?;
        }
        if library.inputs != old.inputs {
            write("inputs.cache", cache_text(texts(&library.inputs)))?;
        }
        if library.outputs != old.outputs {
            write("outputs.cache", cache_text(texts(&library.outputs)))?;
        }
        if library.rarities != old.rarities {
            write("rarity.cache", cache_text(texts(&library.rarities)))?;
        }
        if library.free_area_types != old.free_area_types {
            let lines = library.free_area_types.iter();
            write(
                "freeAreaTypes.cache",
                lines.map(|line| format!("{line}\r\n")).collect(),
            )?;
        }
        if library.icons != old.icons {
            let icons = library.icons();
            let icons: Vec<_> = icons
                .map(|(id, path)| (id, path.to_string_lossy()))
                .collect();
            write(
                "icons.cache",
                cache_text(icons.iter().map(|(id, path)| (*id, path.as_ref()))),
            )?;
        }
        *SHARED.lock().unwrap_or_else(PoisonError::into_inner) = Some(SharedCaches {
            app_dir: app_dir.to_path_buf(),
            stamps: cache_stamps(&temp),
            compatibility: compatibility.clone(),
            library,
        });
        Ok(())
    }

    fn read_modtool_caches(app_dir: &Path, compatibility: &CompatibilityList) -> Self {
        let temp = app_dir.join("Temp");
        let compatible = |key: &str, values: &str| {
            compatibility.is_compatible(key)
                && values
                    .split(';')
                    .all(|token| compatibility.is_compatible(token))
        };
        let read = |name: &str, accept: &dyn Fn(&str, &str) -> bool| {
            let mut map = OrderedMap::default();
            for line in read_cache_lines(&temp.join(name)) {
                if let Some((key, value)) = split_arrow(&line)
                    && accept(key, value)
                {
                    map.insert_if_absent(key, value.to_owned());
                }
            }
            Arc::new(map)
        };
        let mut library = Self {
            icons: Arc::default(),
            regions: read("regions.cache", &|_, _| true),
            inputs: read("inputs.cache", &compatible),
            outputs: read("outputs.cache", &compatible),
            // 44517-44528
            rarities: read("rarity.cache", &|key, rarity| {
                autoit_int(key) > 0 && !rarity.is_empty()
            }),
            free_area_types: read_cache_lines(&temp.join("freeAreaTypes.cache")),
        };
        if library.free_area_types.is_empty() {
            library.free_area_types = Self::new().free_area_types;
        }

        // ADDICON (60678) looks at every picture; thousands of them.
        let graphics = |name: &str| app_dir.join("modgraphics").join("data").join(name);
        let chocolate = graphics("ui/2kimages/main/3dicons/icon_chocolate.png");
        let mut entries: Vec<(String, PathBuf)> = read_cache_lines(&temp.join("icons.cache"))
            .iter()
            .filter_map(|line| split_arrow(line))
            .filter(|(key, _)| autoit_int(key) > 0)
            .map(|(key, value)| (key.to_owned(), PathBuf::from(value)))
            .collect();
        // 44499-44501
        entries.push(("2000006000".to_owned(), chocolate.clone()));
        entries.push(("2000006010".to_owned(), chocolate));
        entries.push((
            "2000006004".to_owned(),
            graphics("modgraphics/icons/icon_chocolate.png"),
        ));
        let files: Vec<&PathBuf> = {
            let mut files: Vec<&PathBuf> = entries.iter().map(|(_, file)| file).collect();
            files.sort();
            files.dedup();
            files
        };
        // A picture that is not unpacked counts when the game has it.
        let exists = parallel(
            &files,
            |_| {},
            |file| file.exists() || super::on_demand::is_known(file),
        );
        let known: HashSet<&PathBuf> = files
            .into_iter()
            .zip(exists)
            .filter_map(|(file, exists)| exists.then_some(file))
            .collect();
        let mut icons = OrderedMap::default();
        for (id, file) in &entries {
            icons.remove(id);
            if known.contains(file) {
                icons.replace(id, file.clone());
            }
        }
        library.icons = Arc::new(icons);
        library
    }
}

/// The dictionaries as last read from or written to the cache files.
struct SharedCaches {
    app_dir: PathBuf,
    stamps: Vec<Option<(u64, SystemTime)>>,
    compatibility: CompatibilityList,
    library: IconLibrary,
}

static SHARED: Mutex<Option<SharedCaches>> = Mutex::new(None);

/// Size and time of the cache files below `temp`.
fn cache_stamps(temp: &Path) -> Vec<Option<(u64, SystemTime)>> {
    [
        "regions.cache",
        "inputs.cache",
        "outputs.cache",
        "freeAreaTypes.cache",
        "icons.cache",
        "rarity.cache",
    ]
    .iter()
    .map(|name| {
        let data = fs::metadata(temp.join(name)).ok()?;
        Some((data.len(), data.modified().ok()?))
    })
    .collect()
}

fn texts(map: &OrderedMap<String>) -> impl Iterator<Item = (&str, &str)> {
    map.iter().map(|(key, value)| (key, value.as_str()))
}

/// `DICTTOFILE` (43178)
fn cache_text<'a>(entries: impl Iterator<Item = (&'a str, &'a str)>) -> String {
    entries
        .map(|(key, value)| format!("{key}->{value}\r\n"))
        .collect()
}

fn read_cache_lines(path: &Path) -> Vec<String> {
    let Ok(bytes) = fs::read(path) else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&bytes);
    let mut text = text.into_owned();
    if text.starts_with('\u{feff}') {
        text.remove(0);
    }
    text.lines()
        .map(str::trim_end)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect()
}

fn split_arrow(line: &str) -> Option<(&str, &str)> {
    let (key, value) = line.split_once("->")?;
    Some((key.trim(), value.trim()))
}
