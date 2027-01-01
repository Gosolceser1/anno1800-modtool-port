//! Where the entries of an assets.xml are, and what each of them mentions.
//!
//! The rules are those of app/asset_entries.py: an entry can hold more <Asset> elements, which
//! belong to it, and its GUID is the one of its own Standard property. All cores look for the
//! tags, each in its part of the text; one then walks over what they found, in order.
//!
//! Where Python's patterns would take a letter, digit or space outside ASCII, None comes back
//! and Python does the work.
use std::thread;

/// Template and parent are looked for in so many characters of an entry
/// (`_movement_asset_split` in app/anno_asset_browser.py).
const HEAD: usize = 400;
/// A part of the text that is worth a thread.
const PART: usize = 1 << 20;
const OPEN: u8 = 0;
const CLOSE: u8 = 1;
const STANDARD: u8 = 2;
const SECTION: u8 = 3;
const FIRST_TAG: u8 = 4;
const MOST_TAGS: usize = 64;

/// How the bytes are read, and what positions count.
#[derive(Clone, Copy, PartialEq)]
pub enum Reading {
    /// Python's patterns on bytes; positions count bytes.
    Bytes,
    /// Python's patterns on the text; positions count characters.
    Characters,
    /// Python's patterns on the text, but positions count bytes.
    TextByBytes,
}

impl Reading {
    pub fn of(number: u32) -> Option<Self> {
        [Self::Bytes, Self::Characters, Self::TextByBytes].get(number as usize).copied()
    }
}

/// One entry; positions are in the unit that was asked for.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Entry {
    pub guid: i64,
    pub start: i64,
    pub end: i64,
    /// Where the name of its template is; both 0 without one.
    pub template_start: i64,
    pub template_end: i64,
    /// Its BaseAssetGUID, -1 without one.
    pub base: i64,
    /// Where the section begins, -1 without one.
    pub section: i64,
    /// A bit for each tag that is somewhere in it.
    pub tags: u64,
}

/// The markers to look for, each beginning with "<".
pub struct Wanted<'a> {
    markers: Vec<(&'a [u8], u8)>,
}

impl<'a> Wanted<'a> {
    /// *tags* are joined by line breaks. None: too many, or no markers.
    pub fn new(section: &'a [u8], tags: &'a [u8]) -> Option<Self> {
        let mut markers: Vec<(&[u8], u8)> =
            vec![(b"<Asset>", OPEN), (b"</Asset>", CLOSE), (b"<Standard>", STANDARD)];
        if !section.is_empty() {
            markers.push((section, SECTION));
        }
        if !tags.is_empty() {
            for (number, tag) in tags.split(|&byte| byte == b'\n').enumerate() {
                if number >= MOST_TAGS {
                    return None;
                }
                markers.push((tag, FIRST_TAG + number as u8));
            }
        }
        let good = markers.iter().all(|(marker, _)| marker.len() > 1 && marker[0] == b'<');
        good.then_some(Self { markers })
    }

    /// The markers by the byte behind their "<".
    fn by_second(&self) -> Vec<Vec<(&'a [u8], u8)>> {
        let mut table = vec![Vec::new(); 256];
        for &(marker, kind) in &self.markers {
            table[marker[1] as usize].push((marker, kind));
        }
        table
    }
}

#[derive(Clone, Copy)]
struct Tag {
    byte: usize,
    /// Its place in the unit that was asked for.
    place: usize,
    kind: u8,
}

fn continues(byte: u8) -> bool {
    byte & 0xC0 == 0x80
}

/// The tags that begin in `from..to`, places counted from there, and how many units it has.
fn tags_in(
    text: &[u8],
    from: usize,
    to: usize,
    table: &[Vec<(&[u8], u8)>],
    characters: bool,
) -> (Vec<Tag>, usize) {
    let mut found = Vec::new();
    let mut inner = 0; // bytes that are not a character of their own
    for (at, &byte) in text[from..to].iter().enumerate() {
        if byte == b'<' {
            let rest = &text[from + at..];
            let Some(&second) = rest.get(1) else { break };
            for &(marker, kind) in &table[second as usize] {
                if rest.starts_with(marker) {
                    found.push(Tag { byte: from + at, place: at - inner, kind });
                }
            }
        }
        inner += usize::from(characters && continues(byte));
    }
    (found, to - from - inner)
}

/// All tags of the text in order.
fn all_tags(text: &[u8], wanted: &Wanted, characters: bool, part: usize) -> Vec<Tag> {
    let table = wanted.by_second();
    let cores = thread::available_parallelism().map_or(1, |cores| cores.get());
    let size = text.len().div_ceil(cores).max(part).max(1);
    let parts: Vec<(Vec<Tag>, usize)> = thread::scope(|scope| {
        let running: Vec<_> = (0..text.len())
            .step_by(size)
            .map(|from| {
                let table = &table;
                let to = (from + size).min(text.len());
                scope.spawn(move || tags_in(text, from, to, table, characters))
            })
            .collect();
        running.into_iter().map(|one| one.join().expect("a part of the text")).collect()
    });
    let mut all = Vec::with_capacity(parts.iter().map(|(tags, _)| tags.len()).sum());
    let mut before = 0;
    for (tags, units) in parts {
        all.extend(tags.into_iter().map(|tag| Tag { place: tag.place + before, ..tag }));
        before += units;
    }
    all
}

/// The entries of *text*; None: Python has to look itself.
pub fn entries(text: &[u8], wanted: &Wanted, reading: Reading) -> Option<Vec<Entry>> {
    entries_by_part(text, wanted, reading, PART)
}

fn entries_by_part(
    text: &[u8],
    wanted: &Wanted,
    reading: Reading,
    part: usize,
) -> Option<Vec<Entry>> {
    let characters = reading != Reading::Bytes;
    let counted = reading == Reading::Characters;
    let mut found = Vec::new();
    let mut standards = Vec::new();
    let (mut depth, mut start, mut place, mut section, mut bits) = (0usize, 0, 0, -1, 0u64);
    for tag in all_tags(text, wanted, counted, part) {
        match tag.kind {
            OPEN => {
                depth += 1;
                if depth == 1 {
                    let length = b"<Asset>".len();
                    (start, place, section, bits) = (tag.byte + length, tag.place + length, -1, 0);
                    standards.clear();
                }
            }
            CLOSE if depth > 0 => {
                depth -= 1;
                if depth > 0 {
                    continue;
                }
                let inside = &text[start..tag.byte];
                if let Some(guid) = own_guid(text, &standards, tag.byte, characters)? {
                    let head = &inside[..head_length(inside, characters)];
                    let name = template(head, characters)?;
                    let at = |byte: usize| (place + units(&head[..byte], counted)) as i64;
                    found.push(Entry {
                        guid,
                        start: place as i64,
                        end: tag.place as i64,
                        template_start: name.map_or(0, |(from, _)| at(from)),
                        template_end: name.map_or(0, |(_, to)| at(to)),
                        base: base(head, characters)?.unwrap_or(-1),
                        section,
                        tags: bits,
                    });
                }
            }
            _ if depth == 0 => {}
            STANDARD => standards.push(tag.byte + b"<Standard>".len()),
            SECTION if section < 0 => section = tag.place as i64,
            SECTION => {}
            kind if kind >= FIRST_TAG => bits |= 1 << (kind - FIRST_TAG),
            _ => {}
        }
    }
    Some(found)
}

fn units(text: &[u8], characters: bool) -> usize {
    text.iter().filter(|&&byte| !(characters && continues(byte))).count()
}

/// How many bytes the first HEAD units of *text* have.
fn head_length(text: &[u8], characters: bool) -> usize {
    text.iter()
        .enumerate()
        .filter(|&(_, &byte)| !(characters && continues(byte)))
        .nth(HEAD)
        .map_or(text.len(), |(at, _)| at)
}

fn find(text: &[u8], marker: &[u8]) -> Option<usize> {
    text.windows(marker.len()).position(|here| here == marker)
}

/// What follows each *marker* of *text*, with where it begins.
fn behind<'a>(text: &'a [u8], marker: &'a [u8]) -> impl Iterator<Item = (usize, &'a [u8])> {
    let mut from = 0;
    std::iter::from_fn(move || {
        let at = from + find(&text[from..], marker)? + marker.len();
        from = at;
        Some((at, &text[at..]))
    })
}

/// How many bytes at the start of *text* are *of_kind*; None when the next one could be a
/// character of that kind outside ASCII.
fn run(text: &[u8], characters: bool, of_kind: impl Fn(u8) -> bool) -> Option<usize> {
    let length = text.iter().position(|&byte| !of_kind(byte)).unwrap_or(text.len());
    let strange = characters && text.get(length).is_some_and(|byte| !byte.is_ascii());
    (!strange).then_some(length)
}

/// *text* without the spaces at its start: `\s*`, which in a str has four more of them.
fn past_spaces(text: &[u8], characters: bool) -> Option<&[u8]> {
    let space = |byte| matches!(byte, 9..=13 | 32) || characters && matches!(byte, 28..=31);
    run(text, characters, space).map(|length| &text[length..])
}

fn number(digits: &[u8]) -> Option<i64> {
    std::str::from_utf8(digits).ok()?.parse().ok()
}

/// The GUID in the first Standard that has one: `Some(None)` without one.
fn own_guid(text: &[u8], standards: &[usize], end: usize, characters: bool) -> Option<Option<i64>> {
    for &from in standards {
        let inside = &text[from..end];
        let inside = &inside[..find(inside, b"</Standard>").unwrap_or(inside.len())];
        for (_, rest) in behind(inside, b"<GUID>") {
            let rest = past_spaces(rest, characters)?;
            let sign = usize::from(rest.first() == Some(&b'-'));
            let digits = run(&rest[sign..], characters, |byte| byte.is_ascii_digit())?;
            if digits > 0
                && past_spaces(&rest[sign + digits..], characters)?.starts_with(b"</GUID>")
            {
                return Some(Some(number(&rest[..sign + digits])?));
            }
        }
    }
    Some(None)
}

/// From where to where in *head* the name of the template is.
fn template(head: &[u8], characters: bool) -> Option<Option<(usize, usize)>> {
    for (at, rest) in behind(head, b"<Template>") {
        let length = run(rest, characters, |byte| byte.is_ascii_alphanumeric() || byte == b'_')?;
        if length > 0 && rest[length..].starts_with(b"</Template>") {
            return Some(Some((at, at + length)));
        }
    }
    Some(None)
}

fn base(head: &[u8], characters: bool) -> Option<Option<i64>> {
    for (_, rest) in behind(head, b"<BaseAssetGUID>") {
        let rest = past_spaces(rest, characters)?;
        let digits = run(rest, characters, |byte| byte.is_ascii_digit())?;
        if digits > 0 {
            return Some(Some(number(&rest[..digits])?));
        }
    }
    Some(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "<Assets><Asset><Template>Häuser</Template><Values><Cost><GUID>7</GUID>\
        </Cost><Standard><Name>é</Name><GUID> 1 </GUID></Standard><Use><Asset>9</Asset></Use>\
        <Walk>a</Walk></Values></Asset><Asset><Template>Ship</Template><BaseAssetGUID>1\
        </BaseAssetGUID><Standard><GUID>-2</GUID></Standard><Slot></Slot></Asset>\
        <Asset><Standard><Name>none</Name></Standard></Asset></Assets>";

    fn found(text: &str, part: usize) -> Option<Vec<Entry>> {
        let wanted = Wanted::new(b"<Walk>", b"<Slot>\n<Use").unwrap();
        entries_by_part(text.as_bytes(), &wanted, Reading::Characters, part)
    }

    #[test]
    fn a_letter_outside_ascii_in_a_name_is_left_to_python() {
        assert!(found(TEXT, PART).is_none());
    }

    #[test]
    fn positions_count_characters_whatever_the_size_of_a_part() {
        let text = TEXT.replace("Häuser", "House");
        let letters: Vec<char> = text.chars().collect();
        let cut =
            |from: i64, to: i64| letters[from as usize..to as usize].iter().collect::<String>();
        for part in [1, 7, 64, PART] {
            let all = found(&text, part).unwrap();
            assert_eq!(all.iter().map(|one| one.guid).collect::<Vec<_>>(), [1, -2]);
            assert_eq!(cut(all[0].template_start, all[0].template_end), "House");
            assert_eq!(cut(all[0].section, all[0].end), "<Walk>a</Walk></Values>");
            assert_eq!((all[0].base, all[0].tags), (-1, 2));
            assert_eq!(cut(all[1].template_start, all[1].template_end), "Ship");
            assert_eq!((all[1].base, all[1].section, all[1].tags), (1, -1, 1));
        }
    }

    #[test]
    fn positions_can_count_bytes_of_the_same_entries() {
        let text = TEXT.replace("Häuser", "House");
        let wanted = Wanted::new(b"<Walk>", b"").unwrap();
        let all = entries(text.as_bytes(), &wanted, Reading::TextByBytes).unwrap();
        let cut = |from: i64, to: i64| &text[from as usize..to as usize];
        assert_eq!(cut(all[0].template_start, all[0].template_end), "House");
        assert_eq!(cut(all[0].section, all[0].end), "<Walk>a</Walk></Values>");
        assert!(cut(all[1].start, all[1].end).ends_with("<Slot></Slot>"));
    }

    #[test]
    fn a_marker_has_to_begin_like_a_tag() {
        assert!(Wanted::new(b"Walk", b"").is_none());
        assert!(Wanted::new(b"", b"<A>\n").is_none());
    }
}
