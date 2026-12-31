//! An XML text as a tree that can be changed, for what a mod changes in a file of the game.
//!
//! The nodes only say where they stand in their text, and what nobody touched is written out as it
//! stood: 92 MB of assets.xml stay the bytes of the game, but for the places a mod changed. As
//! in the games (their reader is pugixml) remarks and mere space between two tags are no nodes.
use std::collections::{HashMap, HashSet};

pub type Place = u32;
pub const NONE: Place = u32::MAX;
/// The node above the first element.
pub const TOP: Place = 0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Top,
    Element,
    Text,
}

#[derive(Clone, Copy, Debug)]
struct Node {
    kind: Kind,
    /// Something below it is not as in its text.
    is_changed: bool,
    is_gone: bool,
    /// Which of the texts it stands in, from where to where, and where its first tag ends.
    text: u32,
    name: u16,
    from: u32,
    to: u32,
    head: u32,
    above: Place,
    first: Place,
    last: Place,
    before: Place,
    next: Place,
}

/// Attributes by name, as they are written.
pub type Attributes = Vec<(String, String)>;

/// A part of a changed text.
#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    /// From where to where in the text that was read first.
    Kept(usize, usize),
    New(Vec<u8>),
}

/// The new bytes at the end of *pieces*.
fn news(pieces: &mut Vec<Piece>) -> &mut Vec<u8> {
    if !matches!(pieces.last(), Some(Piece::New(_))) {
        pieces.push(Piece::New(Vec::new()));
    }
    match pieces.last_mut() {
        Some(Piece::New(own)) => own,
        _ => unreachable!("it was just put there"),
    }
}

/// The *pieces* put together, with the text that was read *first*. None: it is another one.
pub fn together(first: &[u8], pieces: &[Piece]) -> Option<Vec<u8>> {
    let size = |own: &Piece| match own {
        Piece::Kept(from, to) => to - from,
        Piece::New(own) => own.len(),
    };
    let mut found = Vec::with_capacity(pieces.iter().map(size).sum());
    for own in pieces {
        found.extend(match own {
            Piece::Kept(from, to) => first.get(*from..*to)?,
            Piece::New(own) => own,
        });
    }
    Some(found)
}

pub struct Tree {
    texts: Vec<Vec<u8>>,
    nodes: Vec<Node>,
    /// What stands before the first element.
    prologue: usize,
    /// Of nodes that got others than they stand with.
    attributes: HashMap<Place, Attributes>,
    /// The elements with a name, once somebody asked for it.
    named: HashMap<Vec<u8>, Vec<Place>>,
    jumbled: HashSet<Vec<u8>>,
    /// The assets by their number, once somebody asked for one.
    assets: Option<HashMap<Vec<u8>, Vec<Place>>>,
}

fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\r' | b'\n')
}

fn find(text: &[u8], from: usize, what: &[u8]) -> Option<usize> {
    let first = *what.first()?;
    let mut at = from;
    loop {
        at += text.get(at..)?.iter().position(|own| *own == first)?;
        if text[at..].starts_with(what) {
            return Some(at);
        }
        at += 1;
    }
}

/// *text* with the signs that XML writes in another way.
pub fn plain(text: &[u8]) -> Vec<u8> {
    let mut found = Vec::with_capacity(text.len());
    let mut rest = text;
    while let Some(&byte) = rest.first() {
        let end = rest.iter().take(12).position(|own| *own == b';');
        let sign = match (byte, end) {
            (b'&', Some(end)) => named(&rest[1..end]).map(|own| (own, end + 1)),
            _ => None,
        };
        if let Some((sign, size)) = sign {
            found.extend(sign.encode_utf8(&mut [0; 4]).as_bytes());
            rest = &rest[size..];
        } else {
            found.push(byte);
            rest = &rest[1..];
        }
    }
    found
}

fn named(sign: &[u8]) -> Option<char> {
    match sign {
        b"lt" => Some('<'),
        b"gt" => Some('>'),
        b"amp" => Some('&'),
        b"quot" => Some('"'),
        b"apos" => Some('\''),
        _ => {
            let number = std::str::from_utf8(sign.strip_prefix(b"#")?).ok()?;
            let number = match number.strip_prefix(['x', 'X']) {
                Some(own) => u32::from_str_radix(own, 16),
                None => number.parse(),
            };
            char::from_u32(number.ok()?)
        }
    }
}

/// The attributes in the first tag of an element, from behind its name to its end.
fn attributes(tag: &[u8]) -> Attributes {
    let text = String::from_utf8_lossy(tag);
    let (mut found, mut rest) = (Vec::new(), &*text);
    while let Some(at) = rest.find('=') {
        let name = rest[..at].trim().to_owned();
        let value = rest[at + 1..].trim_start();
        let Some(quote) = value.chars().next().filter(|own| matches!(own, '"' | '\'')) else {
            break;
        };
        let Some(size) = value[1..].find(quote) else {
            break;
        };
        found.push((name, value[1..=size].to_owned()));
        rest = &value[size + 2..];
    }
    found
}

impl Tree {
    pub fn read(text: Vec<u8>) -> Result<Self, String> {
        let top = Node {
            kind: Kind::Top,
            is_changed: true,
            is_gone: false,
            text: 0,
            name: 0,
            from: 0,
            to: 0,
            head: 0,
            above: NONE,
            first: NONE,
            last: NONE,
            before: NONE,
            next: NONE,
        };
        let mut own = Self {
            texts: Vec::new(),
            nodes: vec![top],
            prologue: 0,
            attributes: HashMap::new(),
            named: HashMap::new(),
            jumbled: HashSet::new(),
            assets: None,
        };
        let roots = own.adds(text)?;
        let first = roots.first().ok_or("no element")?;
        own.prologue = own.nodes[*first as usize].from as usize;
        for root in roots {
            own.joins(root, TOP, NONE);
        }
        Ok(own)
    }

    /// Read one more *text*. Its outermost elements, which are nowhere in the tree yet.
    pub fn adds(&mut self, text: Vec<u8>) -> Result<Vec<Place>, String> {
        let number = u32::try_from(self.texts.len()).map_err(|_| "too many texts")?;
        if u32::try_from(text.len()).is_err() {
            return Err("larger than 4 GB".into());
        }
        let mut roots = Vec::new();
        // Those that are open, the innermost last.
        let mut open: Vec<Place> = Vec::new();
        let mut at = 0;
        while at < text.len() {
            if text[at] != b'<' {
                let end = find(&text, at, b"<").unwrap_or(text.len());
                if let Some(&above) = open.last()
                    && !text[at..end].iter().copied().all(is_space)
                {
                    let own = self.makes(Kind::Text, number, [at, end, end], 0);
                    self.hangs(own, above);
                }
                at = end;
                continue;
            }
            let rest = &text[at..];
            let ends = |mark: &[u8]| find(&text, at, mark).map(|own| own + mark.len());
            if rest.starts_with(b"<!--") {
                // Behind its four letters: `<!--> words -->` is one remark (a mod has it so).
                let end = find(&text, at + 4, b"-->").ok_or("a remark without an end")?;
                at = end + 3;
            } else if rest.starts_with(b"<![CDATA[") {
                let end = ends(b"]]>").ok_or("a CDATA without an end")?;
                if let Some(&above) = open.last() {
                    let own = self.makes(Kind::Text, number, [at, end, end], 0);
                    self.hangs(own, above);
                }
                at = end;
            } else if rest.starts_with(b"<?") {
                at = ends(b"?>").ok_or("<? without an end")?;
            } else if rest.starts_with(b"<!") {
                at = ends(b">").ok_or("<! without an end")?;
            } else if rest.starts_with(b"</") {
                let end = ends(b">").ok_or("a tag without an end")?;
                let own = open.pop().ok_or("one end too many")?;
                let name = text[at + 2..end - 1].trim_ascii();
                let node = &mut self.nodes[own as usize];
                let from = node.from as usize + 1;
                if &text[from..from + node.name as usize] != name {
                    let line = text[..at].iter().filter(|own| **own == b'\n').count() + 1;
                    let name = String::from_utf8_lossy(name);
                    return Err(format!("line {line}: </{name}> ends something else"));
                }
                node.to = end as u32;
                at = end;
            } else {
                let mut end = at + 1;
                let mut quote = None;
                loop {
                    let byte = *text.get(end).ok_or("a tag without an end")?;
                    match quote {
                        Some(own) if own == byte => quote = None,
                        None if matches!(byte, b'"' | b'\'') => quote = Some(byte),
                        None if byte == b'>' => break,
                        _ => {}
                    }
                    end += 1;
                }
                let is_name = |own: &u8| !is_space(*own) && !matches!(own, b'/' | b'>');
                let name = rest[1..].iter().take_while(|own| is_name(own)).count();
                let size = u16::try_from(name).map_err(|_| "a name without an end")?;
                let own = self.makes(Kind::Element, number, [at, end + 1, end + 1], size);
                match open.last() {
                    Some(&above) => self.hangs(own, above),
                    None => roots.push(own),
                }
                if text[end - 1] != b'/' {
                    open.push(own);
                }
                at = end + 1;
            }
        }
        if !open.is_empty() {
            return Err("an element without an end".into());
        }
        self.texts.push(text);
        Ok(roots)
    }

    fn makes(&mut self, kind: Kind, text: u32, [from, to, head]: [usize; 3], name: u16) -> Place {
        let [from, to, head] = [from, to, head].map(|own| own as u32);
        self.nodes.push(Node {
            kind,
            is_changed: false,
            is_gone: false,
            text,
            name,
            from,
            to,
            head,
            above: NONE,
            first: NONE,
            last: NONE,
            before: NONE,
            next: NONE,
        });
        (self.nodes.len() - 1) as Place
    }

    fn at(&self, own: Place) -> &Node {
        &self.nodes[own as usize]
    }

    /// Put *own* behind the last below *above*.
    fn hangs(&mut self, own: Place, above: Place) {
        let last = self.at(above).last;
        self.nodes[own as usize].above = above;
        self.nodes[own as usize].before = last;
        self.nodes[above as usize].last = own;
        match last {
            NONE => self.nodes[above as usize].first = own,
            _ => self.nodes[last as usize].next = own,
        }
    }

    pub fn kind(&self, own: Place) -> Kind {
        self.at(own).kind
    }

    pub fn is_gone(&self, own: Place) -> bool {
        self.at(own).is_gone
    }

    /// The name of an element; empty for a text.
    pub fn name(&self, own: Place) -> &[u8] {
        let node = self.at(own);
        match node.kind {
            Kind::Element => {
                let from = node.from as usize + 1;
                &self.texts[node.text as usize][from..from + node.name as usize]
            }
            _ => b"",
        }
    }

    pub fn above(&self, own: Place) -> Option<Place> {
        Some(self.at(own).above).filter(|own| *own != NONE)
    }

    pub fn next(&self, own: Place) -> Option<Place> {
        Some(self.at(own).next).filter(|own| *own != NONE)
    }

    pub fn before(&self, own: Place) -> Option<Place> {
        Some(self.at(own).before).filter(|own| *own != NONE)
    }

    pub fn first(&self, own: Place) -> Option<Place> {
        Some(self.at(own).first).filter(|own| *own != NONE)
    }

    pub fn below(&self, own: Place) -> impl Iterator<Item = Place> {
        std::iter::successors(self.first(own), |own| self.next(*own))
    }

    pub fn child(&self, own: Place, name: &[u8]) -> Option<Place> {
        self.below(own).find(|own| self.name(*own) == name)
    }

    /// What follows *own* when everything below *top* is gone through from its beginning.
    fn follows(&self, own: Place, top: Place) -> Option<Place> {
        if let Some(own) = self.first(own) {
            return Some(own);
        }
        let mut own = own;
        while own != top {
            if let Some(next) = self.next(own) {
                return Some(next);
            }
            own = self.above(own)?;
        }
        None
    }

    /// Everything below *top*, without itself.
    pub fn all(&self, top: Place) -> impl Iterator<Item = Place> {
        std::iter::successors(self.follows(top, top), move |own| self.follows(*own, top))
    }

    fn written(&self, own: Place) -> &[u8] {
        let node = self.at(own);
        &self.texts[node.text as usize][node.from as usize..node.to as usize]
    }

    /// All text in *own*.
    pub fn text(&self, own: Place) -> Vec<u8> {
        let one = |own| {
            let text = self.written(own);
            match text.strip_prefix(b"<![CDATA[") {
                Some(rest) => rest.strip_suffix(b"]]>").unwrap_or(rest).to_vec(),
                None if text.contains(&b'&') => plain(text),
                None => text.to_vec(),
            }
        };
        if self.kind(own) == Kind::Text {
            return one(own);
        }
        self.all(own)
            .filter(|own| self.kind(*own) == Kind::Text)
            .flat_map(one)
            .collect()
    }

    /// Whether *own* says *text*, which is asked for each entry of a list.
    pub fn is_text(&self, own: Place, text: &[u8]) -> bool {
        let words = match (self.kind(own), self.first(own)) {
            (Kind::Text, _) => own,
            (_, None) => return text.is_empty(),
            (_, Some(first)) if self.kind(first) == Kind::Text && self.next(first).is_none() => {
                first
            }
            _ => return self.text(own) == text,
        };
        let words = self.written(words);
        // The rest has to be read as it is meant.
        let is_plain = !words.contains(&b'&') && !words.starts_with(b"<");
        if is_plain {
            words == text
        } else {
            self.text(own) == text
        }
    }

    pub fn attributes(&self, own: Place) -> Attributes {
        if let Some(own) = self.attributes.get(&own) {
            return own.clone();
        }
        let node = self.at(own);
        if node.kind != Kind::Element {
            return Vec::new();
        }
        let from = node.from as usize + 1 + node.name as usize;
        attributes(&self.texts[node.text as usize][from..node.head as usize - 1])
    }

    /// The attribute with that name, with its signs as they are meant.
    pub fn attribute(&self, own: Place, name: &str) -> Option<String> {
        let own = self.attributes(own).into_iter().find(|own| own.0 == name)?;
        Some(String::from_utf8_lossy(&plain(own.1.as_bytes())).into_owned())
    }

    /// The attributes of *from* on *to*, over those with the same names.
    pub fn takes_attributes(&mut self, to: Place, from: Place) {
        let others = self.attributes(from);
        if others.is_empty() {
            return;
        }
        let mut all = self.attributes(to);
        for own in others {
            match all.iter_mut().find(|known| known.0 == own.0) {
                Some(known) => known.1 = own.1,
                None => all.push(own),
            }
        }
        self.attributes.insert(to, all);
        self.touches(to);
    }

    /// Without the attributes of that name.
    pub fn loses_attribute(&mut self, own: Place, name: &str) {
        let mut all = self.attributes(own);
        all.retain(|own| own.0 != name);
        self.attributes.insert(own, all);
        self.touches(own);
    }

    fn touches(&mut self, own: Place) {
        let mut at = own;
        while at != NONE && !self.at(at).is_changed {
            self.nodes[at as usize].is_changed = true;
            at = self.at(at).above;
        }
    }

    /// A copy of *own* with all below it, which is nowhere yet.
    pub fn copy(&mut self, own: Place) -> Place {
        let mut node = *self.at(own);
        [node.above, node.first, node.last, node.before, node.next] = [NONE; 5];
        node.is_gone = false;
        self.nodes.push(node);
        let made = (self.nodes.len() - 1) as Place;
        if let Some(own) = self.attributes.get(&own).cloned() {
            self.attributes.insert(made, own);
        }
        let mut child = self.first(own);
        while let Some(own) = child {
            let below = self.copy(own);
            self.hangs(below, made);
            child = self.next(own);
        }
        made
    }

    /// Put *own*, which is nowhere, below *above*: behind *after*, or as the last without one.
    pub fn joins(&mut self, own: Place, above: Place, after: Place) {
        let next = if after == NONE {
            NONE
        } else {
            self.at(after).next
        };
        if next == NONE {
            self.hangs(own, above);
        } else {
            self.puts_before(own, next);
        }
        self.touches(above);
        self.lists(own);
    }

    fn puts_before(&mut self, own: Place, next: Place) {
        let Node { above, before, .. } = *self.at(next);
        let node = &mut self.nodes[own as usize];
        (node.above, node.before, node.next) = (above, before, next);
        self.nodes[next as usize].before = own;
        match before {
            NONE => self.nodes[above as usize].first = own,
            _ => self.nodes[before as usize].next = own,
        }
    }

    /// Put *own*, which is nowhere, right before *next*.
    pub fn joins_before(&mut self, own: Place, next: Place) {
        self.puts_before(own, next);
        self.touches(self.at(next).above);
        self.lists(own);
    }

    /// Take *own* out, with all below it.
    pub fn goes(&mut self, own: Place) {
        let Node {
            above,
            before,
            next,
            ..
        } = *self.at(own);
        if above == NONE {
            return;
        }
        self.touches(above);
        match before {
            NONE => self.nodes[above as usize].first = next,
            _ => self.nodes[before as usize].next = next,
        }
        match next {
            NONE => self.nodes[above as usize].last = before,
            _ => self.nodes[next as usize].before = before,
        }
        let node = &mut self.nodes[own as usize];
        [node.above, node.before, node.next] = [NONE; 3];
        let all: Vec<Place> = self.all(own).chain([own]).collect();
        all.into_iter()
            .for_each(|own| self.nodes[own as usize].is_gone = true);
    }

    /// Give the text *own* the words of the text *from*.
    pub fn says(&mut self, own: Place, from: Place) {
        let Node {
            text,
            from,
            to,
            head,
            ..
        } = *self.at(from);
        let node = &mut self.nodes[own as usize];
        (node.text, node.from, node.to, node.head) = (text, from, to, head);
        self.touches(self.at(own).above);
    }

    /// New words, as a text that is nowhere yet.
    pub fn words(&mut self, text: &str) -> Result<Place, String> {
        let number = u32::try_from(self.texts.len()).map_err(|_| "too many texts")?;
        let text = text
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        let size = text.len();
        self.texts.push(text.into_bytes());
        Ok(self.makes(Kind::Text, number, [0, size, size], 0))
    }

    /// What is new in the tree belongs into the lists that are made already.
    fn lists(&mut self, own: Place) {
        if self.named.is_empty() && self.assets.is_none() {
            return;
        }
        let mut top = own;
        while let Some(above) = self.above(top) {
            top = above;
        }
        if top != TOP {
            return;
        }
        let all: Vec<Place> = [own].into_iter().chain(self.all(own)).collect();
        for own in all {
            if self.kind(own) != Kind::Element {
                continue;
            }
            let name = self.name(own).to_vec();
            if name == b"Asset"
                && let (Some(number), Some(list)) = (self.number(own), &mut self.assets)
            {
                list.entry(number).or_default().push(own);
            }
            if let Some(list) = self.named.get_mut(&name) {
                list.push(own);
                self.jumbled.insert(name);
            }
        }
    }

    /// All elements in the tree with that name; in their order, if not `is_jumbled`.
    pub fn with_name(&mut self, name: &[u8]) -> Vec<Place> {
        if !self.named.contains_key(name) {
            let all = self
                .all(TOP)
                .filter(|own| self.name(*own) == name)
                .collect();
            self.named.insert(name.to_vec(), all);
        }
        self.named[name]
            .iter()
            .copied()
            .filter(|own| !self.is_gone(*own))
            .collect()
    }

    /// Whether new elements with that name stand at the end of the list, wherever they belong.
    pub fn is_jumbled(&self, name: &[u8]) -> bool {
        self.jumbled.contains(name)
    }

    /// Its `Values/Standard/GUID`.
    pub fn number(&self, asset: Place) -> Option<Vec<u8>> {
        let own = self.child(self.child(asset, b"Values")?, b"Standard")?;
        Some(self.text(self.child(own, b"GUID")?))
    }

    /// The elements `Asset` with that number.
    pub fn with_number(&mut self, number: &[u8]) -> Vec<Place> {
        if self.assets.is_none() {
            let mut list: HashMap<Vec<u8>, Vec<Place>> = HashMap::new();
            for own in self.with_name(b"Asset") {
                if let Some(number) = self.number(own) {
                    list.entry(number).or_default().push(own);
                }
            }
            self.assets = Some(list);
        }
        let found = self
            .assets
            .as_ref()
            .and_then(|own| own.get(number))
            .cloned();
        let is_it =
            |own: &Place| !self.is_gone(*own) && self.number(*own).is_some_and(|own| own == number);
        found
            .unwrap_or_default()
            .into_iter()
            .filter(is_it)
            .collect()
    }

    /// The line of its text in which a node begins, from 1.
    pub fn line(&self, own: Place) -> usize {
        let node = self.at(own);
        let before = &self.texts[node.text as usize][..node.from as usize];
        before.iter().filter(|own| **own == b'\n').count() + 1
    }

    /// The whole text as it is now: what stayed as it stands in the first one, and what is new.
    pub fn pieces(&self) -> Vec<Piece> {
        let mut found = vec![Piece::Kept(0, self.prologue)];
        self.below(TOP).for_each(|own| self.writes(own, &mut found));
        news(&mut found).push(b'\n');
        found
    }

    fn writes(&self, own: Place, pieces: &mut Vec<Piece>) {
        let node = self.at(own);
        // A mod's texts are written anew: its remarks do not belong into the file.
        if node.text == 0 && !node.is_changed {
            let (from, to) = (node.from as usize, node.to as usize);
            match pieces.last_mut() {
                Some(Piece::Kept(_, end)) if *end == from => *end = to,
                _ => pieces.push(Piece::Kept(from, to)),
            }
            return;
        }
        let to = news(pieces);
        if node.kind == Kind::Text {
            to.extend(self.written(own));
            return;
        }
        let head = &self.texts[node.text as usize][node.from as usize..node.head as usize - 1];
        match self.attributes.get(&own) {
            Some(all) => {
                to.push(b'<');
                to.extend(self.name(own));
                for (name, value) in all {
                    let quote = if value.contains('"') { '\'' } else { '"' };
                    to.extend(format!(" {name}={quote}{value}{quote}").as_bytes());
                }
            }
            None => to.extend(head.strip_suffix(b"/").unwrap_or(head).trim_ascii_end()),
        }
        if node.first == NONE {
            to.extend(b"/>");
            return;
        }
        to.push(b'>');
        let mut is_nested = false;
        for own in self.below(own) {
            if self.kind(own) == Kind::Element {
                news(pieces).push(b'\n');
                is_nested = true;
            }
            self.writes(own, pieces);
        }
        let to = news(pieces);
        if is_nested {
            to.push(b'\n');
        }
        to.extend(b"</");
        to.extend(self.name(own));
        to.push(b'>');
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "\u{feff}<?xml version=\"1.0\"?>\r\n<A>\r\n  <!-- one --> <B x='1'>b &amp; c</B>\
        \r\n  <B/>\r\n  <C><D>1</D></C>\r\n</A>\r\n";

    fn read() -> Tree {
        Tree::read(TEXT.into()).unwrap()
    }

    fn whole(tree: &Tree) -> String {
        String::from_utf8(together(TEXT.as_bytes(), &tree.pieces()).unwrap()).unwrap()
    }

    fn root(tree: &Tree) -> Place {
        tree.first(TOP).unwrap()
    }

    #[test]
    fn what_nobody_touches_stays_as_it_was() {
        assert_eq!(whole(&read()).trim_end(), TEXT.trim_end());
        assert_eq!(read().pieces().len(), 2);
    }

    #[test]
    fn a_tree_tells_names_texts_and_attributes() {
        let tree = read();
        let names: Vec<&[u8]> = tree.below(root(&tree)).map(|own| tree.name(own)).collect();
        assert_eq!(names, [&b"B"[..], b"B", b"C"]);
        let first = tree.child(root(&tree), b"B").unwrap();
        assert_eq!(tree.text(first), b"b & c");
        assert_eq!(tree.attribute(first, "x").as_deref(), Some("1"));
        assert_eq!(tree.text(root(&tree)), b"b & c1");
    }

    #[test]
    fn only_what_is_changed_is_written_anew() {
        let mut tree = read();
        let own = tree.adds(b"<E><!-- no --><F>2</F> </E>".to_vec()).unwrap()[0];
        let a = root(&tree);
        assert_eq!(tree.with_name(b"F").len(), 0);
        let made = tree.copy(own);
        tree.joins(made, a, tree.first(a).unwrap());
        assert_eq!(tree.with_name(b"F").len(), 1);
        let c = tree.child(a, b"C").unwrap();
        tree.goes(tree.child(a, b"B").unwrap());
        let words = tree.words("3 < 4").unwrap();
        tree.joins_before(words, tree.first(c).unwrap());
        let text = whole(&tree);
        let body = &text[text.find("<A>").unwrap()..];
        let whole = "<A>\n<E>\n<F>2</F>\n</E>\n<B/>\n<C>3 &lt; 4\n<D>1</D>\n</C>\n</A>\n";
        assert_eq!(body, whole);
        assert!(Tree::read(text.into_bytes()).is_ok());
    }

    #[test]
    fn a_remark_does_not_end_within_its_beginning() {
        let tree = Tree::read(b"<A><!--> <B> --><C/></A>".to_vec()).unwrap();
        let names: Vec<&[u8]> = tree.below(root(&tree)).map(|own| tree.name(own)).collect();
        assert_eq!(names, [&b"C"[..]]);
        assert!(Tree::read(b"<A><!--></A>".to_vec()).is_err());
    }

    #[test]
    fn a_damaged_text_is_refused() {
        for own in ["<A><B></A>", "<A>", "<A", "</A>", "words"] {
            assert!(Tree::read(own.into()).is_err(), "{own}");
        }
    }

    #[test]
    fn assets_are_found_by_their_numbers() {
        let one = |own: &str| {
            format!("<Asset><Values><Standard><GUID>{own}</GUID></Standard></Values></Asset>")
        };
        let mut tree = Tree::read(format!("<A>{}{}</A>", one("7"), one("8")).into()).unwrap();
        let seven = tree.with_number(b"7");
        assert_eq!((seven.len(), tree.with_number(b"9").len()), (1, 0));
        let new = tree.adds(one("9").into()).unwrap()[0];
        tree.joins(new, tree.first(TOP).unwrap(), seven[0]);
        tree.goes(seven[0]);
        assert_eq!(tree.with_number(b"9"), [new]);
        assert!(tree.with_number(b"7").is_empty());
    }
}
