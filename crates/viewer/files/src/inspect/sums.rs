//! Checksums of an extracted folder in the list `_checksums.sha1`, to see later whether it is still as it was. The list
//! is that of the Python program: `algo`, `hash`, `size` and `path` with tabs between them.
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use super::Progress;
use super::trees::files;
use crate::archive::each;

/// The name of the list.
pub const SUMS: &str = "_checksums.sha1";
const PART: usize = 64;

/// SHA-1 (FIPS 180-4) of what comes in parts.
struct Sha1 {
    state: [u32; 5],
    rest: Vec<u8>,
    long: u64,
}

impl Sha1 {
    fn new() -> Self {
        Self {
            state: [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0],
            rest: Vec::new(),
            long: 0,
        }
    }

    fn part(&mut self, part: &[u8]) {
        let mut words = [0_u32; 80];
        for (word, four) in words.iter_mut().zip(part.as_chunks::<4>().0.iter()) {
            *word = u32::from_be_bytes([four[0], four[1], four[2], four[3]]);
        }
        for at in 16..80 {
            words[at] =
                (words[at - 3] ^ words[at - 8] ^ words[at - 14] ^ words[at - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = self.state;
        for (at, word) in words.iter().enumerate() {
            let (mix, own) = match at / 20 {
                0 => (b & c | !b & d, 0x5A827999),
                1 => (b ^ c ^ d, 0x6ED9EBA1),
                2 => (b & c | b & d | c & d, 0x8F1BBCDC_u32),
                _ => (b ^ c ^ d, 0xCA62C1D6),
            };
            let next = a
                .rotate_left(5)
                .wrapping_add(mix)
                .wrapping_add(e)
                .wrapping_add(own)
                .wrapping_add(*word);
            (e, d, c, b, a) = (d, c, b.rotate_left(30), a, next);
        }
        for (own, now) in self.state.iter_mut().zip([a, b, c, d, e]) {
            *own = own.wrapping_add(now);
        }
    }

    fn takes(&mut self, mut bytes: &[u8]) {
        self.long += bytes.len() as u64;
        if !self.rest.is_empty() {
            let (first, others) = bytes.split_at(bytes.len().min(PART - self.rest.len()));
            self.rest.extend(first);
            bytes = others;
            if self.rest.len() < PART {
                return;
            }
            let rest = std::mem::take(&mut self.rest);
            self.part(&rest);
        }
        let (parts, rest) = bytes.as_chunks::<PART>();
        self.rest = rest.to_vec();
        parts.iter().for_each(|own| self.part(own));
    }

    fn text(mut self) -> String {
        let bits = self.long * 8;
        let mut end = std::mem::take(&mut self.rest);
        end.push(0x80);
        while end.len() % PART != PART - 8 {
            end.push(0);
        }
        end.extend(bits.to_be_bytes());
        end.as_chunks::<PART>().0.iter().for_each(|own| self.part(own));
        self.state.iter().map(|own| format!("{own:08x}")).collect()
    }
}

/// The checksum of these bytes.
pub fn sha1(bytes: &[u8]) -> String {
    let mut own = Sha1::new();
    own.takes(bytes);
    own.text()
}

fn of_file(path: &Path) -> Result<String, String> {
    let mut file = File::open(path).map_err(|why| why.to_string())?;
    let (mut own, mut part) = (Sha1::new(), vec![0; 1 << 20]);
    loop {
        let long = file.read(&mut part).map_err(|why| why.to_string())?;
        if long == 0 {
            return Ok(own.text());
        }
        own.takes(&part[..long]);
    }
}

/// What was listed, or how it is with what is listed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sums {
    /// So many files the list names, when a folder is compared with it.
    pub listed: usize,
    pub files: usize,
    pub bytes: u64,
    pub missing: Vec<String>,
    /// Not in the list.
    pub extra: Vec<String>,
    pub changed: Vec<String>,
    pub unread: Vec<(String, String)>,
    pub is_stopped: bool,
}

impl Sums {
    pub fn is_clean(&self) -> bool {
        let differs = [&self.missing, &self.extra, &self.changed].iter().any(|own| !own.is_empty());
        !differs && self.unread.is_empty() && !self.is_stopped
    }
}

/// Write the list for all files below *folder* into it. When it is stopped, no list is written.
pub fn write(
    folder: &Path,
    stop: &AtomicBool,
    told: impl Fn(Progress) + Sync,
) -> Result<Sums, String> {
    let all: Vec<_> = files(folder)?.into_values().collect();
    let done = AtomicUsize::new(0);
    let results = each(&all, |own| {
        if stop.load(Ordering::Relaxed) {
            return Err("stopped".into());
        }
        let sum = of_file(&own.path);
        told(Progress { done: done.fetch_add(1, Ordering::Relaxed) + 1, all: all.len() });
        sum
    });
    let mut found = Sums { is_stopped: stop.load(Ordering::Relaxed), ..Sums::default() };
    if found.is_stopped {
        return Ok(found);
    }
    let mut list = String::from("algo\thash\tsize\tpath\n");
    for (own, sum) in all.iter().zip(results) {
        match sum {
            Ok(sum) => {
                list += &format!("sha1\t{sum}\t{}\t{}\n", own.size, own.name);
                found.files += 1;
                found.bytes += own.size;
            }
            Err(why) => found.unread.push((own.name.clone(), why)),
        }
    }
    let to = folder.join(SUMS);
    fs::write(&to, list).map_err(|why| format!("{}: {why}", to.display()))?;
    Ok(found)
}

/// The files of a list by their names in lower case: the name as it is written, and the checksum.
pub type Listed = BTreeMap<String, (String, String)>;

fn listed(text: &str) -> Result<Listed, String> {
    let mut found = Listed::new();
    for line in text.trim_start_matches('\u{feff}').lines().filter(|own| !own.starts_with('#')) {
        let parts: Vec<&str> = line.splitn(4, '\t').collect();
        let &[kind, sum, _, name] = &parts[..] else { continue };
        if kind == "algo" {
            continue;
        }
        if kind != "sha1" {
            return Err(format!("its checksums are {kind}; only sha1 can be read"));
        }
        found.insert(name.to_lowercase(), (name.into(), sum.to_lowercase()));
    }
    if found.is_empty() { Err("it lists no files".into()) } else { Ok(found) }
}

/// Whether the files below *folder* are as the *list* says.
pub fn verify(
    folder: &Path,
    list: &Path,
    stop: &AtomicBool,
    told: impl Fn(Progress) + Sync,
) -> Result<Sums, String> {
    let problem = |why: String| format!("{}: {why}", list.display());
    let text = fs::read_to_string(list).map_err(|why| problem(why.to_string()))?;
    let wanted = listed(&text).map_err(problem)?;
    let there = files(folder)?;
    let both: Vec<_> =
        there.iter().filter_map(|(name, own)| Some((own, &wanted.get(name)?.1))).collect();
    let done = AtomicUsize::new(0);
    let results = each(&both, |(own, sum)| {
        if stop.load(Ordering::Relaxed) {
            return None;
        }
        let is = of_file(&own.path).map(|now| now == **sum);
        told(Progress { done: done.fetch_add(1, Ordering::Relaxed) + 1, all: both.len() });
        Some(is)
    });
    let missing = wanted.iter().filter(|own| !there.contains_key(own.0)).map(|own| own.1.0.clone());
    let extra =
        there.iter().filter(|own| !wanted.contains_key(own.0)).map(|own| own.1.name.clone());
    let (missing, extra) = (missing.collect(), extra.collect());
    let mut found = Sums { listed: wanted.len(), missing, extra, ..Sums::default() };
    for ((own, _), result) in both.iter().zip(results) {
        match result {
            Some(Ok(true)) => {
                found.files += 1;
                found.bytes += own.size;
            }
            Some(Ok(false)) => found.changed.push(own.name.clone()),
            Some(Err(why)) => found.unread.push((own.name.clone(), why)),
            None => {}
        }
    }
    found.is_stopped = stop.load(Ordering::Relaxed);
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksums_are_those_of_the_standard() {
        assert_eq!(sha1(b"abc"), "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(sha1(b""), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
        let long = b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq";
        assert_eq!(sha1(long), "84983e441c3bd26ebaae4aa1f95129e5e54670f1");
        let mut parts = Sha1::new();
        long.chunks(7).for_each(|own| parts.takes(own));
        assert_eq!(parts.text(), sha1(long));
        assert_eq!(sha1(&vec![b'a'; 1_000_000]), "34aa973cd4c4daa4f61eeb2bdbad27316534016f");
    }

    #[test]
    fn a_folder_is_as_its_list_until_a_file_changes() {
        let home = std::env::temp_dir().join(format!("anno-sums-{}", std::process::id()));
        fs::create_dir_all(home.join("d")).unwrap();
        fs::write(home.join("d/A.x"), "one").unwrap();
        fs::write(home.join("b.x"), "two").unwrap();
        let (go, list) = (AtomicBool::new(false), home.join(SUMS));
        let first = write(&home, &go, |_| ()).unwrap();
        let clean = verify(&home, &list, &go, |_| ()).unwrap();
        fs::write(home.join("b.x"), "owt").unwrap();
        fs::rename(home.join("d/A.x"), home.join("d/c.x")).unwrap();
        let own = verify(&home, &list, &go, |_| ()).unwrap();
        fs::remove_dir_all(&home).unwrap();
        assert_eq!((first.files, clean.files, clean.is_clean()), (2, 2, true));
        assert_eq!([clean.listed, own.listed], [2, 2]);
        assert_eq!([&own.missing[0], &own.extra[0], &own.changed[0]], ["d/A.x", "d/c.x", "b.x"]);
    }
}
