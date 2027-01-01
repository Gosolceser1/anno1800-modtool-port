//! Which game is installed in a folder: by the list of files that only one of them has. What the user says about a folder
//! that is not recognised counts until the program ends. The twin of `Install._guess_game` in app/anno_rda_extract.py.
use std::fs::{File, read_dir};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::archive::{MAGIC_SIZE, Shape};
use crate::game::Which;

static SAID: Mutex<Vec<(PathBuf, Which)>> = Mutex::new(Vec::new());

/// The user says which game is in *folder*.
pub fn says(folder: &Path, which: Which) {
    let mut all = SAID.lock().unwrap_or_else(|own| own.into_inner());
    all.retain(|own| own.0 != folder);
    all.push((folder.into(), which));
}

/// None: neither of the two, or not to be recognised (`why`).
pub fn which(folder: &Path) -> Option<Which> {
    let has = |name: &str| folder.join("maindata").join(name).is_file();
    match (has("file_h.db"), has("file.db")) {
        (true, _) => Some(Which::Anno117),
        (false, true) => Some(Which::Anno1800),
        _ => {
            let all = SAID.lock().unwrap_or_else(|own| own.into_inner());
            all.iter().find(|own| own.0 == folder).map(|own| own.1)
        }
    }
}

/// Why the folder of a game is not recognised.
pub fn why(folder: &Path) -> String {
    let data = folder.join("maindata");
    let place = data.display();
    let files = match read_dir(&data) {
        Ok(own) => own.flatten(),
        Err(why) => return format!("cannot inspect game archives in {place}: {why}"),
    };
    let (mut is_new, mut is_old, mut unread) = (false, false, Vec::new());
    for own in files {
        let name = own.file_name().to_string_lossy().into_owned();
        if !name.to_lowercase().ends_with(".rda") {
            continue;
        }
        let mut head = Vec::new();
        match File::open(own.path()).and_then(|file| file.take(MAGIC_SIZE).read_to_end(&mut head)) {
            Ok(_) => {
                let is_of = Shape::told(&head).map(Shape::is_old);
                is_new |= is_of == Some(false);
                is_old |= is_of == Some(true);
            }
            Err(_) => unread.push(name),
        }
    }
    let unread = unread.first().map_or(String::new(), |first| {
        format!("; could not read {} archive(s), first: {first}", unread.len())
    });
    match (is_new, is_old) {
        (true, false) => {
            format!("v2.2 archives in {place} cannot distinguish Anno 117 from Anno 1800")
        }
        (true, true) => format!("mixed or ambiguous RDA versions in {place}: v2.0, v2.2"),
        (false, true) => {
            format!("v2.0 archives in {place} are of Anno 2070, which this program does not open")
        }
        (false, false) => format!(
            "could not identify the Anno version in {place}; expected file_h.db (117), file.db (1800){unread}"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_recognised_or_the_user_says_it() {
        let own = std::env::temp_dir().join(format!("anno-which-{}", std::process::id()));
        let data = own.join("maindata");
        std::fs::create_dir_all(&data).unwrap();
        assert!(which(&own).is_none() && why(&own).contains("could not identify"));
        std::fs::write(data.join("data0.rda"), b"Resource File V2.2 and more than that is there")
            .unwrap();
        assert!(why(&own).contains("cannot distinguish"));
        says(&own, Which::Anno1800);
        assert_eq!(which(&own), Some(Which::Anno1800));
        std::fs::write(data.join("file_h.db"), b"").unwrap();
        assert_eq!(which(&own), Some(Which::Anno117));
        std::fs::remove_dir_all(own).unwrap();
    }
}
