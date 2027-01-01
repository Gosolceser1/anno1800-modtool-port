//! Reads single places of a game's exe from the disk, without taking its hundreds of megabytes into memory.
use std::cell::RefCell;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::Mutex;

const CODE: u64 = 0x2000_0000; // a section that can run
const PIECE: usize = 1 << 20;
const HEADER: usize = 4096; // the first page holds all of the headers

/// What was asked of an exe, for the check of all addresses (`anno_research both addresses`).
#[derive(Clone, Debug, PartialEq)]
pub struct Asked {
    pub address: u64,
    /// The instructions that had to be there; None: it was read without a look at what is there.
    pub code: Option<String>,
    /// Where they are.
    pub found: Option<u64>,
}

static ASKED: Mutex<Option<Vec<Asked>>> = Mutex::new(None);

/// Do *work* and tell what it asked of the exes, on all threads.
pub fn watched<T>(work: impl FnOnce() -> T) -> (T, Vec<Asked>) {
    let own = || ASKED.lock().unwrap_or_else(|own| own.into_inner());
    *own() = Some(Vec::new());
    let done = work();
    let asked = own().take().unwrap_or_default();
    (done, asked)
}

fn note(address: u64, code: Option<&str>, found: Option<u64>) {
    if let Some(all) = ASKED.lock().unwrap_or_else(|own| own.into_inner()).as_mut() {
        all.push(Asked { address, code: code.map(str::to_string), found });
    }
}

struct Section {
    start: u64,
    size: u64,
    offset: u64,
    is_code: bool,
}

pub struct Program {
    file: RefCell<File>,
    sections: Vec<Section>,
    /// The address of its first byte in memory.
    pub base: u64,
}

fn small<const N: usize>(bytes: &[u8], at: usize) -> Option<[u8; N]> {
    bytes.get(at..at.checked_add(N)?)?.try_into().ok()
}

fn long(bytes: &[u8], at: usize) -> Option<u64> {
    small(bytes, at).map(|raw| u64::from(u32::from_le_bytes(raw)))
}

impl Program {
    pub fn open(path: &Path) -> Result<Self, String> {
        let told = |error: std::io::Error| format!("{}: {error}", path.display());
        let mut file = File::open(path).map_err(told)?;
        let mut head = Vec::new();
        file.by_ref().take(HEADER as u64).read_to_end(&mut head).map_err(told)?;
        let (base, sections) =
            Self::sections(&head).ok_or(format!("{}: not a 64-bit program", path.display()))?;
        Ok(Self { file: RefCell::new(file), sections, base })
    }

    fn sections(head: &[u8]) -> Option<(u64, Vec<Section>)> {
        let at = long(head, 0x3c)? as usize;
        let count = usize::from(u16::from_le_bytes(small(head, at + 6)?));
        let optional = at + 24;
        let table = optional + usize::from(u16::from_le_bytes(small(head, at + 20)?));
        let base = u64::from_le_bytes(small(head, optional + 24)?);
        let sections: Option<Vec<Section>> = (0..count)
            .map(|index| {
                let at = table + index * 40;
                Some(Section {
                    start: base + long(head, at + 12)?,
                    size: long(head, at + 16)?,
                    offset: long(head, at + 20)?,
                    is_code: long(head, at + 36)? & CODE != 0,
                })
            })
            .collect();
        Some((base, sections?))
    }

    /// At most *size* bytes of what is at *address*; fewer where its section ends.
    pub fn read(&self, address: u64, size: usize) -> Option<Vec<u8>> {
        let found = self.bytes(address, size);
        note(address, None, found.as_ref().map(|_| address));
        found
    }

    fn bytes(&self, address: u64, size: usize) -> Option<Vec<u8>> {
        let own = self
            .sections
            .iter()
            .find(|one| (one.start..one.start + one.size).contains(&address))?;
        let inside = address - own.start;
        let mut found = Vec::new();
        let mut file = self.file.borrow_mut();
        file.seek(SeekFrom::Start(own.offset + inside)).ok()?;
        file.by_ref().take((own.size - inside).min(size as u64)).read_to_end(&mut found).ok()?;
        Some(found)
    }

    /// Lay into *page*, all 0, what of the file is at *address* on; the first page has the headers.
    pub(crate) fn fill(&self, address: u64, page: &mut [u8]) {
        let mut put = |start: u64, offset: u64, size: u64| {
            let (first, last) =
                (address.max(start), (address + page.len() as u64).min(start + size));
            if first >= last {
                return;
            }
            let into = &mut page[(first - address) as usize..(last - address) as usize];
            let mut file = self.file.borrow_mut();
            if file.seek(SeekFrom::Start(offset + first - start)).is_ok() {
                let _ = file.read(into); // what the file does not have stays 0
            }
        };
        put(self.base, 0, HEADER as u64);
        self.sections.iter().for_each(|own| put(own.start, own.offset, own.size));
    }

    /// Where the first section with code is.
    pub(crate) fn first_code(&self) -> Option<std::ops::Range<u64>> {
        self.sections.iter().find(|own| own.is_code).map(|own| own.start..own.start + own.size)
    }

    pub fn exactly<const N: usize>(&self, address: u64) -> Option<[u8; N]> {
        self.read(address, N)?.try_into().ok()
    }

    /// Where the instructions *pattern* are, with their bytes: "6b ca ??", where ?? is any byte. Looked at first is
    /// *address*, where the build had them that was analysed. In another build they lie elsewhere: then all code is
    /// read for them, and they count only if they are there once.
    pub fn located(&self, address: u64, pattern: &str) -> Option<(u64, Vec<u8>)> {
        let found = self.search(address, pattern);
        note(address, Some(pattern), found.as_ref().map(|(at, _)| *at));
        found
    }

    fn search(&self, address: u64, pattern: &str) -> Option<(u64, Vec<u8>)> {
        let wanted = bytes_of(pattern)?;
        if let Some(code) = self.bytes(address, wanted.len()).filter(|code| fits(code, &wanted)) {
            return Some((address, code));
        }
        let mut found = None;
        for own in self.sections.iter().filter(|own| own.is_code) {
            for start in (own.start..own.start + own.size).step_by(PIECE) {
                // Each piece has the beginning of the next, for what lies across their border.
                let code = self.bytes(start, PIECE + wanted.len() - 1)?;
                for (at, part) in
                    code.windows(wanted.len()).enumerate().filter(|(_, part)| fits(part, &wanted))
                {
                    if found.replace((start + at as u64, part.to_vec())).is_some() {
                        return None;
                    }
                }
            }
        }
        found
    }

    /// The first *count* addresses in a row, each less than *step* above the one before it, of which *fits* makes
    /// something. All of the file is read for them.
    pub fn rising<T>(
        &self,
        count: usize,
        step: u64,
        fits: impl Fn(&[u64]) -> Option<T>,
    ) -> Option<T> {
        let end = self.sections.iter().map(|own| own.start + own.size).max()?;
        let mut run: Vec<u64> = Vec::new();
        for own in &self.sections {
            run.clear();
            for start in (own.start..own.start + own.size).step_by(PIECE) {
                let data = self.bytes(start, PIECE)?;
                // One more that fits nowhere ends what reaches the end of the section.
                let last = (data.len() < PIECE || start + PIECE as u64 == own.start + own.size)
                    .then_some(0);
                let longs = data.as_chunks::<8>().0.iter().map(|own| u64::from_le_bytes(*own));
                for value in longs.chain(last) {
                    if run.last().is_some_and(|&before| value > before && value - before < step) {
                        run.push(value);
                        continue;
                    }
                    if run.len() == count
                        && let Some(found) = fits(&run)
                    {
                        return Some(found);
                    }
                    run.clear();
                    if (self.base..end).contains(&value) {
                        run.push(value);
                    }
                }
            }
        }
        None
    }

    /// The text of one-byte letters at *address*.
    pub fn text(&self, address: u64) -> Option<String> {
        let letters = self.read(address, 256)?;
        let end = letters.iter().position(|&letter| letter == 0)?;
        String::from_utf8(letters[..end].to_vec()).ok().filter(|text| !text.is_empty())
    }

    /// The text of four-byte letters at *address*, as the grammars in the exes have them; it ends with all bits set.
    pub fn long_text(&self, address: u64) -> Option<String> {
        let raw = self.read(address, 256)?;
        let mut letters = raw
            .as_chunks::<4>()
            .0
            .iter()
            .map(|four| u32::from_le_bytes([four[0], four[1], four[2], four[3]]));
        let mut text = String::new();
        loop {
            match letters.next()? {
                0 | u32::MAX => return Some(text).filter(|text| !text.is_empty()),
                letter => text.push(char::from_u32(letter).filter(char::is_ascii_graphic)?),
            }
        }
    }

    /// The text of two-byte letters at *address*.
    pub fn wide_text(&self, address: u64) -> Option<String> {
        let letters: Vec<u16> = self
            .read(address, 512)?
            .as_chunks::<2>()
            .0
            .iter()
            .map(|two| u16::from_le_bytes([two[0], two[1]]))
            .collect();
        let end = letters.iter().position(|&letter| letter == 0)?;
        String::from_utf16(&letters[..end]).ok().filter(|text| !text.is_empty())
    }
}

fn bytes_of(pattern: &str) -> Option<Vec<Option<u8>>> {
    let digits: String = pattern.split_whitespace().collect();
    let pairs = (0..digits.len()).step_by(2).map(|at| digits.get(at..at + 2));
    let own: Option<Vec<Option<u8>>> = pairs
        .map(|pair| match pair? {
            "??" => Some(None),
            pair => u8::from_str_radix(pair, 16).ok().map(Some),
        })
        .collect();
    own.filter(|own| own.iter().any(Option::is_some))
}

fn fits(code: &[u8], wanted: &[Option<u8>]) -> bool {
    code.len() == wanted.len()
        && code.iter().zip(wanted).all(|(byte, own)| own.is_none_or(|own| own == *byte))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instructions_are_found_where_they_are_once() {
        let path = std::env::temp_dir().join(format!("anno_program_{}.bin", std::process::id()));
        let mut code = vec![0_u8; PIECE + 100];
        code[PIECE - 1..PIECE + 2].copy_from_slice(&[0x6b, 0xca, 7]); // across a border
        code[50..53].copy_from_slice(&[0x11, 0x22, 0x33]);
        code[90..93].copy_from_slice(&[0x11, 0x22, 0x33]);
        std::fs::write(&path, &code).unwrap();
        let section = Section { start: 0x1000, size: code.len() as u64, offset: 0, is_code: true };
        let own = Program {
            file: RefCell::new(File::open(&path).unwrap()),
            sections: vec![section],
            base: 0,
        };
        assert_eq!(
            own.located(0x1000, "6bca??"),
            Some((0x1000 + PIECE as u64 - 1, vec![0x6b, 0xca, 7]))
        );
        assert_eq!(own.located(0x1000, "11 22 33"), None);
        assert_eq!(own.located(0x1000 + 90, "11 22 33").map(|(at, _)| at), Some(0x1000 + 90));
        assert_eq!((bytes_of("??"), bytes_of("6b c")), (None, None));
        let run: Vec<u8> =
            [0x1010_u64, 0x1018, 0x1020].iter().flat_map(|own| own.to_le_bytes()).collect();
        code[PIECE - 16..PIECE + 8].copy_from_slice(&run); // across a border
        std::fs::write(&path, &code).unwrap();
        assert_eq!(own.rising(3, 16, |own| Some(own.to_vec())), Some(vec![0x1010, 0x1018, 0x1020]));
        assert_eq!(own.rising(2, 16, |own| Some(own.to_vec())), None);
        drop(own);
        std::fs::remove_file(path).unwrap();
    }
}
