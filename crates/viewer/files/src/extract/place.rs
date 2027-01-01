//! The folder that files are written to.
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::ErrorKind;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::Order;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetDiskFreeSpaceExW(
        folder: *const u16,
        free: *mut u64,
        all: *mut u64,
        whole: *mut u64,
    ) -> i32;
}

const SIGNS: [char; 2] = ['/', '\\'];

pub(super) struct Place {
    root: PathBuf,
    /// The folder of the game with its links followed.
    game: PathBuf,
    /// The folders below the root that are there and are not in the game.
    known: Mutex<HashSet<PathBuf>>,
}

/// *path* with its links followed, as far as it is there.
fn real(path: &Path) -> Result<PathBuf, String> {
    let path = std::path::absolute(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut behind = Vec::new();
    for own in path.ancestors() {
        if let Ok(found) = fs::canonicalize(own) {
            return Ok(behind.into_iter().rev().fold(found, |path, name| path.join(name)));
        }
        behind.extend(own.file_name());
    }
    Err(format!("{}: there is no such drive", path.display()))
}

/// Windows does not tell letters apart by their case.
fn is_below(path: &Path, folder: &Path) -> bool {
    let small = |path: &Path| PathBuf::from(path.to_string_lossy().to_lowercase());
    small(path).starts_with(small(folder))
}

/// Whether *path* is that folder of a game or in it, however it is written: with other capital letters, "..", or a link.
pub fn is_in_game(path: &Path, game: &Path) -> bool {
    real(path).is_ok_and(|own| real(game).is_ok_and(|game| is_below(&own, &game)))
}

/// A name that would lead elsewhere is refused.
pub(super) fn check(name: &str) -> Result<(), String> {
    let is_wrong = |part: &str| matches!(part, "" | "." | "..") || part.contains(':');
    if name.split(SIGNS).any(is_wrong) {
        return Err("its name would lead out of the folder".into());
    }
    Ok(())
}

/// The free bytes of the disk of *folder*, which need not be there; None: Windows does not tell.
pub fn free_on(folder: &Path) -> Option<u64> {
    let folder = folder.ancestors().find(|own| own.is_dir())?;
    let name: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
    let (mut free, mut all, mut whole) = (0, 0, 0);
    // SAFETY: the name ends with 0, and the three numbers outlive the call.
    let is_known =
        unsafe { GetDiskFreeSpaceExW(name.as_ptr(), &mut free, &mut all, &mut whole) } != 0;
    is_known.then_some(free)
}

impl Place {
    pub fn new(root: &Path, game: &Path) -> Result<Self, String> {
        if root.as_os_str().is_empty() {
            return Err("no folder to write to".into());
        }
        let (own, game) = (real(root)?, real(game)?);
        if is_below(&own, &game) || is_below(&game, &own) {
            return Err(format!(
                "{}: that is the folder of the game, or around it",
                root.display()
            ));
        }
        Ok(Self { root: own, game, known: Mutex::default() })
    }

    pub fn make(&self) -> Result<(), String> {
        fs::create_dir_all(&self.root).map_err(|error| format!("{}: {error}", self.root.display()))
    }

    pub fn has_room_for(&self, bytes: u64) -> Result<(), String> {
        if let Some(free) = free_on(&self.root).filter(|&free| bytes > free) {
            let size = |bytes: u64| bytes as f64 / f64::from(1 << 30);
            return Err(format!(
                "the disk has {:.1} GB free, and {:.1} GB are to be written",
                size(free),
                size(bytes)
            ));
        }
        Ok(())
    }

    /// Where the file *name* of the game goes.
    pub fn file(&self, name: &str) -> Result<PathBuf, String> {
        check(name)?;
        Ok(name.split(SIGNS).fold(self.root.clone(), |path, part| path.join(part)))
    }

    /// A folder below the root can be a link into the game.
    fn outside(&self, folder: &Path) -> Result<(), String> {
        let mut known = self.known.lock().unwrap_or_else(|known| known.into_inner());
        if known.contains(folder) {
            return Ok(());
        }
        if is_below(&real(folder)?, &self.game) {
            return Err("its folder is a link into the game".into());
        }
        known.insert(folder.into());
        Ok(())
    }

    /// Whether a file with the *name* is there, whatever is in it.
    pub fn has(&self, name: &str) -> bool {
        self.file(name).is_ok_and(|path| path.is_file())
    }

    /// When the file was written that is there with that *size*.
    pub fn written(&self, name: &str, size: u64) -> Option<SystemTime> {
        let found = self.file(name).ok().and_then(|path| fs::metadata(path).ok());
        found.filter(|found| found.is_file() && found.len() == size)?.modified().ok()
    }

    /// Writes beside the file first: what fails leaves the old one as it was. *time*: when the file was made, in
    /// seconds since 1970; None: now.
    pub fn write(&self, name: &str, bytes: &[u8], time: Option<u64>) -> Result<(), String> {
        let path = self.file(name)?;
        let folder = path.parent().unwrap_or(&self.root);
        self.outside(folder)?;
        let say = |error: std::io::Error| error.to_string();
        fs::create_dir_all(folder).map_err(say)?;
        let mut half = path.clone().into_os_string();
        half.push(format!(".{}.tmp", std::process::id()));
        let half = PathBuf::from(half);
        let dated = || match time {
            Some(time) => File::options()
                .write(true)
                .open(&half)?
                .set_modified(UNIX_EPOCH + Duration::from_secs(time)),
            None => Ok(()),
        };
        let written = fs::write(&half, bytes).and_then(|()| dated());
        let result = written.and_then(|()| match fs::rename(&half, &path) {
            Err(error) if error.kind() == ErrorKind::PermissionDenied => {
                writable(&path)?;
                fs::rename(&half, &path)
            }
            result => result,
        });
        if result.is_err() {
            let _ = fs::remove_file(&half);
        }
        result.map_err(say)
    }

    /// Takes a file away, and the folders that are empty then. Whether there was one.
    pub fn remove(&self, name: &str, order: &Order) -> Result<bool, String> {
        let path = self.file(name)?;
        if !path.is_file() {
            return Ok(false);
        }
        self.outside(path.parent().unwrap_or(&self.root))?;
        if order.is_trial {
            return Ok(true);
        }
        fs::remove_file(&path).map_err(|error| error.to_string())?;
        let above = path.ancestors().skip(1).take_while(|folder| *folder != self.root);
        for folder in above.filter(|_| !order.keeps_empty) {
            // One that is not empty stays.
            if fs::remove_dir(folder).is_err() {
                break;
            }
        }
        Ok(true)
    }
}

/// A file of an earlier run can be read-only.
fn writable(path: &Path) -> std::io::Result<()> {
    let mut rights = fs::metadata(path)?.permissions();
    // On Windows this is only the mark of the file itself.
    #[allow(clippy::permissions_set_readonly_false)]
    rights.set_readonly(false);
    fs::set_permissions(path, rights)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("anno-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(path.join("game/maindata")).unwrap();
        path
    }

    fn order(is_trial: bool) -> Order {
        Order { is_trial, ..Order::default() }
    }

    #[test]
    fn nothing_goes_into_the_game() {
        let own = folder("place");
        let game = own.join("game");
        for wrong in [
            game.clone(),
            game.join("maindata/new"),
            own.clone(),
            own.join("GAME/x"),
            PathBuf::new(),
        ] {
            assert!(Place::new(&wrong, &game).is_err(), "{}", wrong.display());
        }
        let place = Place::new(&own.join("game files"), &game).unwrap();
        for wrong in ["../a", "a/../b", "C:/a", "/a", "a//b", "a:b", ""] {
            assert!(place.file(wrong).is_err(), "{wrong}");
        }
        fs::remove_dir_all(own).unwrap();
    }

    #[test]
    fn the_game_is_known_however_its_path_is_written() {
        let own = folder("written");
        let game = own.join("game");
        let link = own.join("link");
        // A junction needs no rights of an administrator.
        let made = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .args([&link, &game])
            .output()
            .unwrap();
        assert!(made.status.success());
        for inside in [
            game.clone(),
            game.join("not there").join("a.txt"),
            own.join("GAME").join("MainData"),
            own.join("other").join("..").join("game").join("a.txt"),
            link.join("maindata").join("a.txt"),
        ] {
            assert!(is_in_game(&inside, &game), "{}", inside.display());
        }
        for outside in [own.clone(), own.join("game files"), own.join("a.txt")] {
            assert!(!is_in_game(&outside, &game), "{}", outside.display());
        }
        fs::remove_dir(&link).unwrap(); // the link, not what it leads to
        assert!(game.join("maindata").is_dir());
        fs::remove_dir_all(own).unwrap();
    }

    #[test]
    fn a_file_is_replaced_and_taken_away_again() {
        let own = folder("write");
        let place = Place::new(&own.join("out"), &own.join("game")).unwrap();
        place.write("data/A/b.txt", b"one", None).unwrap();
        let path = own.join("out/data/A/b.txt");
        let mut rights = fs::metadata(&path).unwrap().permissions();
        rights.set_readonly(true);
        fs::set_permissions(&path, rights).unwrap();
        let made = 1_600_000_000; // long before the writing
        place.write("data/A/b.txt", b"three", Some(made)).unwrap();
        let written = place.written("data/A/b.txt", 5).unwrap();
        assert_eq!(written.duration_since(UNIX_EPOCH).unwrap(), Duration::from_secs(made));
        assert_eq!(fs::read(&path).unwrap(), b"three");
        assert!(place.written("data/a/B.txt", 5).is_some());
        assert!(place.written("data/a/b.txt", 3).is_none());
        assert!(place.has("data/a/B.txt") && !place.has("data/a") && !place.has("data/a/c.txt"));
        place.write("data/c.txt", b"", None).unwrap();
        assert_eq!(place.remove("data/a/b.txt", &order(true)), Ok(true));
        assert_eq!(place.remove("data/a/b.txt", &order(false)), Ok(true));
        assert_eq!(place.remove("data/a/b.txt", &order(false)), Ok(false));
        let left: Vec<_> = fs::read_dir(own.join("out/data"))
            .unwrap()
            .flatten()
            .map(|one| one.file_name())
            .collect();
        assert_eq!(left, ["c.txt"]);
        fs::remove_dir_all(own).unwrap();
    }
}
