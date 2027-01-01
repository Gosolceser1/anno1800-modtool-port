//! The game's binary tag files (FileDB) as a tree, in the three layouts they ship in.
//!
//! The twin of app/filedb_tree.py. A file is a run of nodes and, at its end, the names of the tags and of the
//! attributes. A tag opens, holds nodes and is closed by an empty node; an attribute holds bytes. The last eight bytes
//! tell the layout: two marked ones with nodes of 32 bits, padded to eight bytes, and an unmarked one of 16 bits.
use std::collections::HashMap;

/// Numbers from here on are attributes.
const FIRST_ATTRIBUTE: u16 = 0x8000;
const MARKS: [[u8; 8]; 2] =
    [[8, 0, 0, 0, 0xfd, 0xff, 0xff, 0xff], [8, 0, 0, 0, 0xfe, 0xff, 0xff, 0xff]];
const PADDING: usize = 8;

#[derive(Clone, Debug, PartialEq)]
pub enum Held<'a> {
    Bytes(&'a [u8]),
    Nodes(Vec<Entry<'a>>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry<'a> {
    /// "" for an entry of a list.
    pub name: String,
    pub held: Held<'a>,
}

pub(crate) type Names = HashMap<u16, String>;

/// The first tag of that name among *nodes*.
pub fn child<'t, 'a>(nodes: &'t [Entry<'a>], name: &str) -> Option<&'t [Entry<'a>]> {
    nodes.iter().find_map(|one| match &one.held {
        Held::Nodes(own) if one.name == name => Some(&own[..]),
        _ => None,
    })
}

/// The bytes of the last attribute of that name among *nodes*.
pub fn bytes<'a>(nodes: &[Entry<'a>], name: &str) -> Option<&'a [u8]> {
    nodes.iter().rev().find_map(|one| match one.held {
        Held::Bytes(own) if one.name == name => Some(own),
        _ => None,
    })
}

/// None: these are no FileDB bytes.
pub fn read(data: &[u8]) -> Option<Vec<Entry<'_>>> {
    let (nodes, names) = parts(data)?;
    let mut open: Vec<Entry> = vec![Entry { name: String::new(), held: Held::Nodes(Vec::new()) }];
    for node in nodes {
        let (number, content) = node?;
        if number == 0 {
            if open.len() == 1 {
                break;
            }
            close(&mut open);
            continue;
        }
        let name = names.get(&number).cloned().unwrap_or_default();
        if number < FIRST_ATTRIBUTE {
            open.push(Entry { name, held: Held::Nodes(Vec::new()) });
        } else if let Some(Entry { held: Held::Nodes(own), .. }) = open.last_mut() {
            own.push(Entry { name, held: Held::Bytes(content) });
        }
    }
    while open.len() > 1 {
        close(&mut open);
    }
    match open.pop()?.held {
        Held::Nodes(own) => Some(own),
        Held::Bytes(_) => None,
    }
}

/// What `visit` comes by.
pub enum Met<'t, 'a> {
    /// What a tag holds that lies in a list of that name.
    One(&'t str, &'t [Entry<'a>]),
    /// An attribute that lies in none of the lists.
    Bytes(&'a [u8]),
}

/// Goes through a large file without the tree of it all, which takes ten times the memory of the
/// file: only what lies in one of the *lists*, at any depth, becomes a tree, one tag after the
/// other. A list in another list is a part of that. None: these are no FileDB bytes; then nothing
/// was told.
pub fn visit<'a>(data: &'a [u8], lists: &[&str], mut tells: impl FnMut(Met<'_, 'a>)) -> Option<()> {
    let (nodes, names) = parts(data)?;
    if nodes.clone().any(|own| own.is_none()) {
        return None;
    }
    // How many tags are open outside of the lists, in which list this is, and what is open there.
    let (mut depth, mut list, mut open) = (0_usize, None, Vec::<Entry>::new());
    for (number, content) in nodes.flatten() {
        let name = || names.get(&number).map_or("", String::as_str);
        match (number, list) {
            (0, None) if depth == 0 => break,
            (0, None) => depth -= 1,
            (0, Some(_)) if open.is_empty() => list = None,
            (0, Some(own)) => ends(&mut open, own, &mut tells),
            (1..FIRST_ATTRIBUTE, None) => match lists.iter().find(|own| **own == name()) {
                Some(own) => list = Some(*own),
                None => depth += 1,
            },
            (1..FIRST_ATTRIBUTE, Some(_)) => {
                open.push(Entry { name: name().into(), held: Held::Nodes(Vec::new()) });
            }
            (_, None) => tells(Met::Bytes(content)),
            (_, Some(_)) => {
                if let Some(Entry { held: Held::Nodes(own), .. }) = open.last_mut() {
                    own.push(Entry { name: name().into(), held: Held::Bytes(content) });
                }
            }
        }
    }
    while let (Some(own), false) = (list, open.is_empty()) {
        ends(&mut open, own, &mut tells);
    }
    Some(())
}

/// The tag that was opened last is closed: a part of the one before it, or one of the *list*.
fn ends<'a>(open: &mut Vec<Entry<'a>>, list: &str, tells: &mut impl FnMut(Met<'_, 'a>)) {
    if open.len() > 1 {
        close(open);
    } else if let Some(Entry { held: Held::Nodes(own), .. }) = open.pop() {
        tells(Met::One(list, &own));
    }
}

fn parts(data: &[u8]) -> Option<(Nodes<'_>, Names)> {
    let last = data.len().checked_sub(8)?;
    let is_wide = MARKS.iter().any(|mark| data[last..] == mark[..]);
    let (tags, names) = if is_wide {
        let at = data.len().checked_sub(16)?;
        let (tags, attributes) = (four(data, at)?, four(data, at + 4)?);
        let mut names = table(data, tags)?;
        names.extend(table(data, attributes)?);
        (tags, names)
    } else {
        let tags = four(data, data.len() - 4)?;
        let (mut names, after) = short_table(data, tags)?;
        names.extend(short_table(data, after)?.0);
        (tags, names)
    };
    Some((Nodes { data: data.get(..tags)?, at: 0, is_wide }, names))
}

fn close(open: &mut Vec<Entry>) {
    let done = open.pop();
    if let (Some(done), Some(Entry { held: Held::Nodes(own), .. })) = (done, open.last_mut()) {
        own.push(done);
    }
}

fn four(data: &[u8], at: usize) -> Option<usize> {
    let raw: [u8; 4] = data.get(at..at.checked_add(4)?)?.try_into().ok()?;
    Some(u32::from_le_bytes(raw) as usize)
}

fn two(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(data.get(at..at.checked_add(2)?)?.try_into().ok()?))
}

/// The nodes one after the other: the number and what it holds. None: it is cut off there.
#[derive(Clone)]
struct Nodes<'a> {
    data: &'a [u8],
    at: usize,
    is_wide: bool,
}

impl<'a> Nodes<'a> {
    fn wide(&mut self) -> Option<(u16, &'a [u8])> {
        let (size, number) = (four(self.data, self.at)?, four(self.data, self.at + 4)?);
        let from = self.at + 8;
        let content = self.data.get(from..from.checked_add(size)?)?;
        self.at = from + size.next_multiple_of(PADDING);
        Some((number as u16, content))
    }

    fn short(&mut self) -> Option<(u16, &'a [u8])> {
        let number = two(self.data, self.at)?;
        let (mut size, mut from) = (0, self.at + 2);
        if number >= FIRST_ATTRIBUTE {
            (size, from) = length(self.data, from)?;
        }
        self.at = from.checked_add(size)?;
        Some((number, self.data.get(from..self.at)?))
    }
}

impl<'a> Iterator for Nodes<'a> {
    type Item = Option<(u16, &'a [u8])>;

    fn next(&mut self) -> Option<Self::Item> {
        let least = if self.is_wide { 8 } else { 2 };
        if self.at + least > self.data.len() {
            return None;
        }
        let own = if self.is_wide { self.wide() } else { self.short() };
        if own.is_none() {
            self.at = self.data.len();
        }
        Some(own)
    }
}

/// A count, that many numbers, then the names.
pub(crate) fn table(data: &[u8], at: usize) -> Option<Names> {
    let count = four(data, at)?;
    let mut names = data
        .get(at.checked_add(count.checked_mul(2)?)?.checked_add(4)?..)?
        .split(|&letter| letter == 0);
    (0..count).map(|index| Some((two(data, at + 4 + 2 * index)?, text(names.next()?)))).collect()
}

fn text(raw: &[u8]) -> String {
    match String::from_utf8_lossy(raw) {
        // The number 1 of the tags and the first of the attributes: an entry of a list.
        name if name == "None" => String::new(),
        name => name.into_owned(),
    }
}

/// A count, then each name with its number; and where it ends.
fn short_table(data: &[u8], at: usize) -> Option<(Names, usize)> {
    let (count, mut at) = length(data, at)?;
    let mut names = Names::new();
    for _ in 0..count {
        let own = data.get(at..)?;
        let end = own.iter().position(|&letter| letter == 0)?;
        names.insert(two(own, end + 1)?, text(&own[..end]));
        at += end + 3;
    }
    Some((names, at))
}

/// A number in groups of seven bits, the lowest first; the top bit says that more follow.
fn length(data: &[u8], mut at: usize) -> Option<(usize, usize)> {
    let mut value = 0_usize;
    for shift in (0..usize::BITS).step_by(7) {
        let one = *data.get(at)?;
        at += 1;
        value |= usize::from(one & 0x7f) << shift;
        if one < 0x80 {
            return Some((value, at));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_old_file_is_a_tree() {
        let mut data = vec![2, 0, 0, 0x80, 2, 7, 9, 0, 0];
        let tags = data.len() as u32;
        data.extend(b"\x01Config\0\x02\0\x01None\0\x00\x80");
        data.extend(tags.to_le_bytes());
        let found = read(&data).unwrap();
        assert_eq!(bytes(child(&found, "Config").unwrap(), ""), Some(&[7, 9][..]));
        assert_eq!((child(&found, "Other"), read(&data[..12])), (None, None));
    }

    #[test]
    fn a_marked_file_is_padded() {
        let node = |size: u32, number: u32| [size.to_le_bytes(), number.to_le_bytes()].concat();
        let mut data =
            [node(0, 2), node(1, 0x8001), vec![5, 0, 0, 0, 0, 0, 0, 0], node(0, 0)].concat();
        let tags = data.len() as u32;
        data.extend([&1_u32.to_le_bytes()[..], &[2, 0], b"Box\0"].concat());
        let attributes = data.len() as u32;
        data.extend([&1_u32.to_le_bytes()[..], &[1, 0x80], b"Size\0"].concat());
        data.extend([tags.to_le_bytes(), attributes.to_le_bytes()].concat());
        data.extend(MARKS[0]);
        let found = read(&data).unwrap();
        assert_eq!(bytes(child(&found, "Box").unwrap(), "Size"), Some(&[5][..]));
    }

    /// Tags 2 to 4 are Box, List and One; the attribute 0x8001 has one byte.
    fn older(nodes: &[u8]) -> Vec<u8> {
        let tags = nodes.len() as u32;
        let mut data = nodes.to_vec();
        data.extend(b"\x03Box\0\x02\0List\0\x03\0One\0\x04\0\x01Size\0\x01\x80");
        data.extend(tags.to_le_bytes());
        data
    }

    #[test]
    fn a_visit_tells_the_lists_alone() {
        let own = |own: u8| [1, 0x80, 1, own];
        let one = |held: &[u8]| [&[4, 0], held, &[0, 0]].concat();
        // <Box> 1 <List> <One> 2 <List><One/></List> </One> <One> 3 </One> </List> 4 </Box> 5
        let inner = [&[3, 0][..], &one(&[]), &[0, 0]].concat();
        let list = [&[3, 0][..], &one(&[&own(2)[..], &inner].concat()), &one(&own(3)), &[0, 0]];
        let nodes = [&[2, 0][..], &own(1), &list.concat(), &own(4), &[0, 0], &own(5)].concat();
        let told = |data: &[u8]| {
            let mut told = Vec::new();
            let whole = visit(data, &["List"], |met| match met {
                Met::One(list, own) => told.push((list.to_owned(), bytes(own, "Size").unwrap()[0])),
                Met::Bytes(own) => told.push((String::new(), own[0])),
            });
            (whole, told)
        };
        let data = older(&nodes);
        let is = [("", 1), ("List", 2), ("List", 3), ("", 4), ("", 5)];
        assert_eq!(told(&data), (Some(()), is.map(|own| (own.0.to_owned(), own.1)).to_vec()));
        // The tree says the same, and what is cut off is told by neither.
        let tree = read(&data).unwrap();
        assert_eq!(bytes(child(&tree, "Box").unwrap(), "Size"), Some(&[4][..]));
        let cut = older(&nodes[..nodes.len() - 1]);
        assert_eq!((told(&cut), read(&cut)), ((None, Vec::new()), None));
    }
}
