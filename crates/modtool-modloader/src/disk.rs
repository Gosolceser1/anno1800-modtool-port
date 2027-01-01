//! Files on the disk, also those in a .zip: a path may lead through one (`C:/x/mod.zip/data/a.cfg`),
//! which is then a folder like any other. Nothing is unpacked to the disk: a file is unpacked in
//! memory when somebody reads it. What a modder sends is read by these alone (`mods.rs`, `patch/`).
//!
//! A .zip comes from anywhere, so it is not trusted: a name that leads out of it is not taken, nor
//! is a program, and no size that it names is believed (`Zip::bytes`). Each is told (`refused`).
use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::extract::crc32;
use crate::inflate::{MOST, inflate_raw};

/// What Windows would run, and what a mod does not need to be seen. Our own choice, not the games'.
const PROGRAMS: [&str; 18] = [
    "exe", "dll", "com", "scr", "bat", "cmd", "ps1", "psm1", "vbs", "vbe", "js", "jse", "wsf",
    "hta", "msi", "msix", "lnk", "reg",
];
/// The marks of a .zip, by its specification (APPNOTE.TXT of PKWARE, 4.3): of a file, of its line in
/// the list at the end, and of the end; with their sizes.
const FILE: ([u8; 4], usize) = (*b"PK\x03\x04", 30);
const LINE: ([u8; 4], usize) = (*b"PK\x01\x02", 46);
const END: ([u8; 4], usize) = (*b"PK\x05\x06", 22);
/// A remark behind the end is as long as two bytes can say.
const REMARK: u64 = u16::MAX as u64;

struct Packed {
    /// As the .zip writes it.
    name: String,
    /// Where its own head begins.
    at: u64,
    stored: u64,
    size: u64,
    is_deflated: bool,
    sum: u32,
    time: u64,
}

#[derive(Default)]
struct Zip {
    /// By the name in lower case, as Windows finds a file.
    files: HashMap<String, Packed>,
    /// What each folder has in it, both in lower case, and as it is written.
    folders: HashMap<String, BTreeMap<String, String>>,
    refused: Vec<String>,
}

type Known = HashMap<PathBuf, (u64, Option<SystemTime>, Arc<Zip>)>;
static KNOWN: Mutex<Option<Known>> = Mutex::new(None);

fn short(own: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([own[at], own[at + 1]])
}

fn long(own: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([own[at], own[at + 1], own[at + 2], own[at + 3]])
}

fn read_at(file: &mut File, at: u64, size: u64) -> Result<Vec<u8>, String> {
    let mut own = Vec::new();
    file.seek(SeekFrom::Start(at))
        .map_err(|why| why.to_string())?;
    file.take(size)
        .read_to_end(&mut own)
        .map_err(|why| why.to_string())?;
    if own.len() as u64 == size {
        Ok(own)
    } else {
        Err("it ends too early".into())
    }
}

/// The parts of a *name* in a .zip. Err: why it is not taken.
fn parts(name: &str) -> Result<Vec<&str>, &'static str> {
    if name.starts_with(['/', '\\']) {
        return Err("it begins at the root of a drive");
    }
    if name.contains([':', '\0']) {
        return Err("it names a drive");
    }
    let all: Vec<&str> = name
        .split(['/', '\\'])
        .filter(|own| !own.is_empty() && *own != ".")
        .collect();
    if all.contains(&"..") {
        return Err("it leads out of the .zip");
    }
    Ok(all)
}

/// The time of a .zip, which counts from 1980 and knows no zone, in seconds since 1970.
fn seconds(day: u16, time: u16) -> u64 {
    let (year, month) = (
        1980 + u64::from(day >> 9),
        u64::from(day >> 5 & 15).clamp(1, 12),
    );
    // Years that begin in March: the day that some years have more is their last.
    let (year, month) = if month > 2 {
        (year, month - 3)
    } else {
        (year - 1, month + 9)
    };
    let days = year * 365 + year / 4 - year / 100
        + year / 400
        + (month * 153 + 2) / 5
        + u64::from(day & 31).max(1)
        - 1;
    // 1970-01-01 counted so.
    let days = days - 719_468;
    let (hours, minutes) = (u64::from(time >> 11), u64::from(time >> 5 & 63));
    days * 86400 + hours * 3600 + minutes * 60 + u64::from(time & 31) * 2
}

impl Zip {
    fn read(path: &Path) -> Result<Self, String> {
        let mut file = File::open(path).map_err(|why| why.to_string())?;
        let size = file.metadata().map_err(|why| why.to_string())?.len();
        let from = size.saturating_sub(END.1 as u64 + REMARK);
        let last = read_at(&mut file, from, size - from)?;
        let is_end = |at: &usize| last[*at..].starts_with(&END.0);
        let end = (0..(last.len() + 1).saturating_sub(END.1))
            .rev()
            .find(is_end);
        let end = end.ok_or("it is no .zip, or its end is missing")?;
        let own = &last[end..];
        let (many, wide, at) = (short(own, 10), long(own, 12), long(own, 16));
        if many == u16::MAX || wide == u32::MAX || at == u32::MAX {
            return Err("it is a .zip for very large files (ZIP64), which is not read".into());
        }
        let list = u64::from(at)..u64::from(at) + u64::from(wide);
        if list.end > from + end as u64 {
            return Err("its list of files is damaged".into());
        }
        let list = read_at(&mut file, list.start, list.end - list.start)?;
        let mut zip = Self::default();
        let mut rest = &list[..];
        for _ in 0..many {
            if rest.len() < LINE.1 || !rest.starts_with(&LINE.0) {
                return Err("its list of files is damaged".into());
            }
            let ends = [28, 30, 32].map(|at| usize::from(short(rest, at)));
            let (line, more) = rest.split_at(LINE.1);
            let name = more.get(..ends[0]).ok_or("its list of files is damaged")?;
            zip.takes(line, &String::from_utf8_lossy(name));
            rest = more
                .get(ends.iter().sum()..)
                .ok_or("its list of files is damaged")?;
        }
        Ok(zip)
    }

    /// One *line* of the list, and its *name*.
    fn takes(&mut self, line: &[u8], name: &str) {
        let parts = match parts(name) {
            Ok(own) => own,
            Err(why) => return self.refused.push(format!("{name}: not taken: {why}")),
        };
        let Some((last, around)) = parts.split_last() else {
            return;
        };
        let is_folder = name.ends_with(['/', '\\']);
        let ending = last.rsplit_once('.').map_or("", |own| own.1).to_lowercase();
        let why = match short(line, 10) {
            _ if is_folder => None,
            _ if PROGRAMS.contains(&ending.as_str()) => Some("a program"),
            _ if short(line, 8) & 1 != 0 => Some("it has a password"),
            0 | 8 => None,
            _ => Some("it is packed in a way that is not read"),
        };
        if let Some(why) = why {
            return self.refused.push(format!("{name}: not taken: {why}"));
        }
        let mut folder = String::new();
        for part in around.iter().chain(is_folder.then_some(last)) {
            let own = part.to_lowercase();
            self.folders
                .entry(folder.clone())
                .or_default()
                .insert(own.clone(), (*part).into());
            folder = below(&folder, &own);
            self.folders.entry(folder.clone()).or_default();
        }
        if is_folder {
            return;
        }
        let own = last.to_lowercase();
        self.folders
            .entry(folder.clone())
            .or_default()
            .insert(own.clone(), (*last).into());
        let packed = Packed {
            name: name.into(),
            at: long(line, 42).into(),
            stored: long(line, 20).into(),
            size: long(line, 24).into(),
            is_deflated: short(line, 10) == 8,
            sum: long(line, 16),
            time: seconds(short(line, 14), short(line, 12)),
        };
        if let Some(first) = self.files.insert(below(&folder, &own), packed) {
            self.refused.push(format!(
                "{}: it is there twice, the last one is taken",
                first.name
            ));
        }
    }

    fn bytes(&self, zip: &Path, name: &str) -> Result<Vec<u8>, String> {
        let own = self
            .files
            .get(name)
            .ok_or("there is no such file in the .zip")?;
        // A small file can say that it is a huge one.
        let most = if own.is_deflated {
            own.stored.saturating_mul(MOST as u64)
        } else {
            own.stored
        };
        if own.size > most {
            return Err("it is damaged: it cannot be as large as it says".into());
        }
        let mut file = File::open(zip).map_err(|why| why.to_string())?;
        let head = read_at(&mut file, own.at, FILE.1 as u64)?;
        if !head.starts_with(&FILE.0) {
            return Err("it is damaged: it does not begin where the list says".into());
        }
        let skips = FILE.1 as u64 + u64::from(short(&head, 26)) + u64::from(short(&head, 28));
        let bytes = read_at(&mut file, own.at + skips, own.stored)?;
        let bytes = if own.is_deflated {
            let size = usize::try_from(own.size).map_err(|why| why.to_string())?;
            inflate_raw(&bytes, size).ok_or("it is damaged")?
        } else {
            bytes
        };
        if crc32(&bytes) == own.sum {
            Ok(bytes)
        } else {
            Err("it is damaged".into())
        }
    }
}

fn below(folder: &str, name: &str) -> String {
    if folder.is_empty() {
        name.into()
    } else {
        format!("{folder}/{name}")
    }
}

pub fn is_zip(path: &Path) -> bool {
    path.extension()
        .is_some_and(|own| own.eq_ignore_ascii_case("zip"))
        && path.is_file()
}

/// The .zip through which *path* leads, or which it is, and what it is called in there, in lower
/// case; None there: it leads out of it.
fn through(path: &Path) -> Option<(&Path, Option<String>)> {
    let zip = path.ancestors().find(|own| is_zip(own))?;
    let mut inside: Vec<String> = Vec::new();
    for part in path.strip_prefix(zip).ok()?.components() {
        match part {
            Component::Normal(own) => inside.push(own.to_string_lossy().to_lowercase()),
            Component::CurDir => {}
            _ if inside.pop().is_some() => {}
            _ => return Some((zip, None)),
        }
    }
    Some((zip, Some(inside.join("/"))))
}

/// The list of a .zip, read anew when the file is another one than it was.
fn zip(path: &Path) -> Result<Arc<Zip>, String> {
    let about = fs::metadata(path).map_err(|why| why.to_string())?;
    let (size, time) = (about.len(), about.modified().ok());
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    let known = known.get_or_insert_default();
    if let Some(own) = known.get(path).filter(|own| (own.0, own.1) == (size, time)) {
        return Ok(own.2.clone());
    }
    let own = Arc::new(Zip::read(path)?);
    known.insert(path.into(), (size, time, own.clone()));
    Ok(own)
}

pub fn read(path: &Path) -> Result<Vec<u8>, String> {
    match through(path) {
        Some((own, Some(name))) => zip(own)?.bytes(own, &name),
        Some((_, None)) => Err("it leads out of the .zip".into()),
        None => fs::read(path).map_err(|why| why.to_string()),
    }
}

/// What is in a *folder*, by name.
pub fn sorted(folder: &Path) -> Result<Vec<PathBuf>, String> {
    let told = |why: String| format!("{}: {why}", folder.display());
    let mut all: Vec<PathBuf> = match through(folder) {
        Some((own, name)) => {
            let zip = zip(own).map_err(told)?;
            let inside = name.as_ref().and_then(|name| zip.folders.get(name));
            let inside = inside.ok_or_else(|| told("there is no such folder".into()))?;
            inside.values().map(|own| folder.join(own)).collect()
        }
        None => {
            let all = fs::read_dir(folder).map_err(|why| told(why.to_string()))?;
            all.flatten().map(|own| own.path()).collect()
        }
    };
    all.sort_by_cached_key(|path| {
        modtool_core::files::windows_order_key(
            &path.file_name().unwrap_or_default().to_string_lossy(),
        )
    });
    Ok(all)
}

/// A .zip is a folder, also a damaged one: who reads it is told why.
pub fn is_dir(path: &Path) -> bool {
    match through(path) {
        Some((own, Some(name))) => {
            name.is_empty() || zip(own).is_ok_and(|own| own.folders.contains_key(&name))
        }
        Some(_) => false,
        None => path.is_dir(),
    }
}

pub fn is_file(path: &Path) -> bool {
    match through(path) {
        Some((own, Some(name))) => zip(own).is_ok_and(|own| own.files.contains_key(&name)),
        Some(_) => false,
        None => path.is_file(),
    }
}

/// How many bytes a file has, and when it was changed, in seconds since 1970.
pub fn about(path: &Path) -> Option<(u64, u64)> {
    if let Some((own, name)) = through(path) {
        let zip = zip(own).ok()?;
        return zip.files.get(&name?).map(|own| (own.size, own.time));
    }
    let own = fs::metadata(path).ok()?;
    let time = own
        .modified()
        .ok()
        .and_then(|own| own.duration_since(UNIX_EPOCH).ok());
    Some((own.len(), time.map_or(0, |own| own.as_secs())))
}

/// What of a .zip was not taken, and why. Nothing for a folder.
pub fn refused(path: &Path) -> Vec<String> {
    if !is_zip(path) {
        return Vec::new();
    }
    zip(path).map_or_else(|_| Vec::new(), |own| own.refused.clone())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A .zip of *files*, stored as they are: name, bytes, how it says that it is packed.
    pub(crate) fn packed(files: &[(&str, &[u8], u16)]) -> Vec<u8> {
        let (mut made, mut list) = (Vec::new(), Vec::new());
        for (name, bytes, method) in files {
            let at = made.len() as u32;
            let mut head = Vec::new();
            // 2026-12-29, 13:14:16.
            for own in [
                0_u16,
                *method,
                13 << 11 | 14 << 5 | 8,
                46 << 9 | 12 << 5 | 29,
            ] {
                head.extend(own.to_le_bytes());
            }
            for own in [crc32(bytes), bytes.len() as u32, bytes.len() as u32] {
                head.extend(own.to_le_bytes());
            }
            head.extend((name.len() as u16).to_le_bytes());
            head.extend([0, 0]);
            made.extend(FILE.0);
            made.extend([20, 0]);
            made.extend(&head);
            made.extend(name.as_bytes());
            made.extend(*bytes);
            list.extend(LINE.0);
            list.extend([20, 0, 20, 0]);
            list.extend(&head);
            list.extend([0; 10]);
            list.extend(at.to_le_bytes());
            list.extend(name.as_bytes());
        }
        let many = (files.len() as u16).to_le_bytes();
        let (at, wide) = (
            (made.len() as u32).to_le_bytes(),
            (list.len() as u32).to_le_bytes(),
        );
        made.extend(list);
        made.extend(END.0);
        made.extend([0; 4]);
        made.extend([many, many].concat());
        made.extend([wide, at].concat());
        made.extend([0, 0]);
        made
    }

    /// A file that goes with the test.
    struct Place(PathBuf);

    impl Drop for Place {
        fn drop(&mut self) {
            _ = fs::remove_file(&self.0);
        }
    }

    fn place(name: &str, bytes: &[u8]) -> Place {
        let own = std::env::temp_dir().join(format!("anno-{name}-{}.zip", std::process::id()));
        fs::write(&own, bytes).unwrap();
        Place(own)
    }

    #[test]
    fn a_zip_is_a_folder() {
        let files: [(&str, &[u8], u16); 3] = [
            ("Mod/Data/A.cfg", b"one", 0),
            ("Mod/maps/", b"", 0),
            ("Mod\\b.txt", b"two", 0),
        ];
        let own = place("folder", &packed(&files));
        let root = own.0.join("Mod");
        assert!(is_dir(&own.0) && is_dir(&root) && is_dir(&root.join("maps")));
        assert!(!is_dir(&root.join("Data/A.cfg")) && is_file(&root.join("data/a.CFG")));
        assert_eq!(sorted(&own.0).unwrap(), std::slice::from_ref(&root));
        assert_eq!(
            sorted(&root).unwrap(),
            ["b.txt", "Data", "maps"].map(|own| root.join(own))
        );
        assert_eq!(read(&root.join("Data/../data/a.cfg")).unwrap(), b"one");
        // 2026-12-29T13:14:16Z
        assert_eq!(about(&root.join("b.txt")), Some((3, 1_798_550_056)));
        assert!(read(&root.join("c.txt")).is_err() && sorted(&root.join("no")).is_err());
        assert!(refused(&own.0).is_empty());
    }

    #[test]
    fn no_name_leads_out_and_no_program_comes_in() {
        let bad = [
            "../a.cfg",
            "x/../../a.cfg",
            "C:/a.cfg",
            "/a.cfg",
            "\\\\pc\\a.cfg",
            "x/Run.EXE",
        ];
        let mut files: Vec<(&str, &[u8], u16)> =
            bad.iter().map(|own| (*own, &b"x"[..], 0)).collect();
        files.extend([
            ("ok.cfg", &b"x"[..], 0),
            ("odd.cfg", b"x", 99),
            ("OK.cfg", b"y", 0),
        ]);
        let own = place("bad", &packed(&files));
        assert_eq!(sorted(&own.0).unwrap(), [own.0.join("OK.cfg")]);
        assert_eq!(read(&own.0.join("ok.cfg")).unwrap(), b"y");
        let told = refused(&own.0);
        assert_eq!(told.len(), 8, "{told:?}");
        assert!(
            bad.iter()
                .zip(&told)
                .all(|(name, told)| told.starts_with(name))
        );
        // Nor does a path that somebody asks for: the .zip itself lies there.
        let out = own.0.join("..").join(own.0.file_name().unwrap());
        assert!(read(&out).is_err() && !is_file(&out) && about(&out).is_none());
    }

    #[test]
    fn a_damaged_zip_is_told() {
        let whole = packed(&[("a.cfg", b"some bytes", 0), ("b.cfg", b"others", 8)]);
        for cut in 0..whole.len() {
            let own = place("cut", &whole[..cut]);
            assert!(is_dir(&own.0) && sorted(&own.0).is_err(), "{cut}");
        }
        let mut other = whole.clone();
        let at = other.windows(4).position(|own| own == b"some").unwrap();
        other[at] = b'S';
        let own = place("other", &other);
        assert_eq!(read(&own.0.join("a.cfg")).unwrap_err(), "it is damaged");
        assert!(read(&own.0.join("b.cfg")).is_err());
    }

    #[test]
    fn sorted_lists_a_folder_in_windows_order() {
        let dir = std::env::temp_dir().join(format!("anno-order-{}", std::process::id()));
        _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let names = ["-m", "1", "a", "B1", "b10", "b9", "k", "_u"];
        for name in names {
            fs::write(dir.join(name), b"x").unwrap();
        }
        let listed: Vec<String> = sorted(&dir)
            .unwrap()
            .into_iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        _ = fs::remove_dir_all(&dir);
        assert_eq!(listed, names);
    }

    #[test]
    #[ignore = "needs a .zip in ANNO_ZIP, and the same as a folder in ANNO_LOOSE"]
    fn a_real_zip_has_the_same_files_as_its_folder() {
        fn compare(one: &Path, other: &Path) -> usize {
            let (own, next) = (sorted(one).unwrap(), sorted(other).unwrap());
            assert_eq!(own.len(), next.len(), "{}", one.display());
            let pair = |(own, next): (&PathBuf, &PathBuf)| {
                assert_eq!(own.file_name(), next.file_name());
                if is_dir(own) {
                    return compare(own, next);
                }
                assert_eq!(
                    read(own).unwrap(),
                    fs::read(next).unwrap(),
                    "{}",
                    own.display()
                );
                1
            };
            own.iter().zip(&next).map(pair).sum()
        }
        let zip = PathBuf::from(std::env::var("ANNO_ZIP").unwrap());
        let folder = PathBuf::from(std::env::var("ANNO_LOOSE").unwrap());
        let files = compare(&zip.join(folder.file_name().unwrap()), &folder);
        println!("{files} files the same, refused: {:?}", refused(&zip));
        assert!(files > 0);
    }
}
