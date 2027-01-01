//! One asset with everything that it inherits, the nearest first: from its BaseAssetGUID, then from its template, then
//! from the values in properties.xml for the properties that it has.
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use super::{rules_117, rules_1800};
use crate::assets;
use crate::catalogue::{self, one_line, plain};
use crate::cfg::Node;
use crate::game::{Game, Which};
use crate::parts::gather;

const ICON: &str = "standard/iconfilename";

/// An amount of something, with the picture that the game has for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Good {
    pub amount: String,
    pub name: String,
    pub icon: String,
}

pub(crate) type Item = HashMap<String, String>;

pub(crate) struct Entry<'a> {
    pub guid: i64,
    pub template: String,
    /// The `<Values>` of the asset and of those above it, then the `<Properties>` of the template.
    levels: Vec<Rc<Node>>,
    reader: &'a Reader<'a>,
}

/// The template and the values of an asset.
type Base = (String, Option<Rc<Node>>);

pub(crate) struct Reader<'a> {
    which: Which,
    raw: &'a [u8],
    /// By guid: where it is in the file, and its base.
    places: HashMap<i64, (usize, usize, i64)>,
    templates: HashMap<String, Rc<Node>>,
    usual: Vec<Node>,
    texts: HashMap<String, String>,
    /// The names of the regions by their RegionID.
    regions: HashMap<String, String>,
    /// What others inherit from.
    bases: RefCell<HashMap<i64, Base>>,
    names: RefCell<HashMap<i64, String>>,
    icons: RefCell<HashMap<i64, String>>,
}

/// The first element at *path*, "a/b/c", in the order of the text.
fn down<'a>(node: &'a Node, path: &str) -> Option<&'a Node> {
    let (name, rest) = path.split_once('/').map_or((path, None), |(name, rest)| (name, Some(rest)));
    let mut all = node.children.iter().filter(|one| one.name == name);
    match rest {
        Some(rest) => all.find_map(|one| down(one, rest)),
        None => all.next(),
    }
}

/// The items of a *list*; one that names an InheritedIndex goes on from that one of *before*.
fn gone_on(list: &Node, before: &[Node]) -> Vec<Node> {
    let items = list.children.iter().filter(|own| own.name == "item").map(|item| {
        let index =
            down(item, "vectorelement/inheritedindex").and_then(|own| own.text.parse().ok());
        let base = index.and_then(|index: usize| before.get(index)).cloned();
        let mut own = base.unwrap_or_else(|| Node { name: "item".into(), ..Node::default() });
        for field in item.children.iter().filter(|own| own.name != "vectorelement") {
            let mut field = field.clone();
            let at = own.children.iter().position(|own| own.name == field.name);
            if field.child("item").is_some() {
                let before = at.map_or(&[][..], |at| &own.children[at].children);
                field.children = gone_on(&field, before);
            }
            match at {
                Some(at) => own.children[at] = field,
                None => own.children.push(field),
            }
        }
        own
    });
    items.collect()
}

/// A text of the game without its markup, in one line.
fn bare(text: &str) -> String {
    let mut found = String::new();
    let whole = plain(text);
    let mut rest = whole.as_str();
    while let Some(start) = rest.find('<') {
        let Some(end) = rest[start..].find('>') else { break };
        found.push_str(&rest[..start]);
        found.push(' ');
        rest = &rest[start + end + 1..];
    }
    one_line(&(found + rest))
}

fn small(game: &Game, name: &str) -> Result<String, String> {
    game.bytes(name).map(|raw| String::from_utf8_lossy(&raw).into_owned())
}

impl<'a> Reader<'a> {
    pub fn new(game: &Game, raw: &'a [u8], entries: &[assets::Entry]) -> Result<Self, String> {
        let from = catalogue::sources(game.which);
        let texts =
            catalogue::shown(game)?.into_iter().map(|(id, text)| (id, bare(&text))).collect();
        let own = Node::read(&small(game, from.templates)?);
        let mut all = Vec::new();
        gather(&own, "template", &mut all);
        let templates = all.into_iter().filter_map(|one| {
            Some((one.value("name").to_string(), Rc::new(one.child("properties")?.clone())))
        });
        let mut usual = Vec::new();
        defaults(Node::read(&small(game, from.properties)?), &mut usual);
        let place =
            |one: &assets::Entry| (one.guid, (one.start as usize, one.end as usize, one.base));
        let mut own = Self {
            which: game.which,
            raw,
            places: entries.iter().map(place).collect(),
            templates: templates.collect(),
            usual,
            texts,
            regions: HashMap::new(),
            bases: RefCell::default(),
            names: RefCell::default(),
            icons: RefCell::default(),
        };
        let is_region = |one: &&assets::Entry| {
            raw[one.template_start as usize..one.template_end as usize] == *b"Region"
        };
        let regions = entries.iter().filter(is_region).filter_map(|one| {
            let entry = own.entry(one.guid)?;
            Some((entry.value("region/regionid"), entry.name()))
        });
        own.regions = regions.collect();
        own.names.borrow_mut().clear();
        Ok(own)
    }

    fn own(&self, guid: i64) -> Option<(String, Option<Rc<Node>>, i64)> {
        let (start, end, base) = *self.places.get(&guid)?;
        let mut node = Node::read(&String::from_utf8_lossy(&self.raw[start..end]));
        let template = node.value("template").to_string();
        let values = node.children.iter().position(|one| one.name == "values");
        Some((template, values.map(|at| Rc::new(node.children.swap_remove(at))), base))
    }

    /// The `RegionID` that is *id* but for its capitals, and what the game shows for that region.
    pub fn region(&self, id: &str) -> Option<(&str, &str)> {
        let own = self.regions.iter().find(|own| own.0.eq_ignore_ascii_case(id))?;
        Some((own.0, own.1))
    }

    pub fn entry(&self, guid: i64) -> Option<Entry<'_>> {
        let (mut template, values, mut base) = self.own(guid)?;
        let mut levels: Vec<Rc<Node>> = values.into_iter().collect();
        let mut seen = vec![guid];
        while !seen.contains(&base)
            && let Some(&(.., next)) = self.places.get(&base)
        {
            let known = self.bases.borrow().get(&base).cloned();
            let (above, values) = known.unwrap_or_else(|| {
                let own = self
                    .own(base)
                    .map(|(template, values, _)| (template, values))
                    .unwrap_or_default();
                self.bases.borrow_mut().insert(base, own.clone());
                own
            });
            if template.is_empty() {
                template = above;
            }
            levels.extend(values);
            seen.push(base);
            base = next;
        }
        levels.extend(self.templates.get(&template).cloned());
        Some(Entry { guid, template, levels, reader: self })
    }

    fn kept(
        &self,
        all: &RefCell<HashMap<i64, String>>,
        guid: &str,
        of: impl Fn(&Entry) -> String,
    ) -> String {
        let Ok(guid) = guid.parse() else { return String::new() };
        if let Some(known) = all.borrow().get(&guid) {
            return known.clone();
        }
        let found = self.entry(guid).map_or(String::new(), |entry| of(&entry));
        all.borrow_mut().insert(guid, found.clone());
        found
    }
}

/// The `<DefaultValues>` of all groups.
fn defaults(node: Node, found: &mut Vec<Node>) {
    let is_group = node.name == "group";
    let mut inside = Vec::new();
    for one in node.children {
        if is_group && one.name == "defaultvalues" {
            found.push(one);
        } else {
            inside.push(one);
        }
    }
    inside.into_iter().for_each(|one| defaults(one, found));
}

impl Entry<'_> {
    pub fn which(&self) -> Which {
        self.reader.which
    }

    pub fn name(&self) -> String {
        match self.reader.which {
            Which::Anno1800 => rules_1800::name(self),
            Which::Anno117 => rules_117::name(self),
        }
    }

    /// The English text with that number; "" without one.
    pub fn text(&self, id: &str) -> &str {
        self.reader.texts.get(id).map_or("", String::as_str)
    }

    /// The name of the asset with that number.
    pub fn name_of(&self, guid: &str) -> String {
        self.reader.kept(&self.reader.names, guid, |entry| entry.name())
    }

    /// The asset that the number at *path* names.
    pub fn linked(&self, path: &str) -> Option<Entry<'_>> {
        self.reader.entry(self.value(path).parse().ok()?)
    }

    /// With the usual values, when the object has the property that *path* starts with.
    fn all(&self, path: &str) -> impl DoubleEndedIterator<Item = &Node> {
        let owner = path.split('/').next().unwrap_or("");
        let has = self.levels.iter().any(|level| level.child(owner).is_some());
        self.levels.iter().map(Rc::as_ref).chain(&self.reader.usual).filter(move |_| has)
    }

    /// What the nearest that has something at *path* has there, with all that is in it.
    pub fn node(&self, path: &str) -> Option<&Node> {
        self.levels
            .iter()
            .filter_map(|level| down(level, path))
            .find(|own| !own.children.is_empty())
    }

    pub fn icon(&self) -> String {
        self.value(ICON)
    }

    /// What the entry itself has at *path*.
    pub fn own(&self, path: &str) -> &str {
        self.levels.first().and_then(|level| down(level, path)).map_or("", |one| &one.text)
    }

    /// The text of *field* in each item of the list at *path* of the entry itself.
    pub fn own_texts(&self, path: &str, field: &str) -> Vec<String> {
        let list = self.levels.first().and_then(|level| down(level, path));
        let items =
            list.into_iter().flat_map(|list| &list.children).filter(|one| one.name == "item");
        items.map(|item| item.value(field).to_string()).collect()
    }

    /// The first text at *path*; "" when no level gives one.
    pub fn value(&self, path: &str) -> String {
        let mut found =
            self.all(path).filter_map(|level| down(level, path)).filter(|one| !one.text.is_empty());
        found.next().map_or(String::new(), |one| one.text.clone())
    }

    pub fn number(&self, path: &str) -> f64 {
        self.value(path).parse().unwrap_or(0.0)
    }

    /// The fields of each item of the list at *path*. A level that has the list, even an empty one, replaces what it
    /// inherits (0x142051760 of Anno 1800, 0x1428681d0 of the older Anno 117); an item that names an InheritedIndex goes
    /// on from that item.
    pub fn items(&self, path: &str) -> Vec<Item> {
        let mut found: Vec<Item> = Vec::new();
        for list in self.all(path).rev().filter_map(|level| down(level, path)) {
            let items = list.children.iter().filter(|one| one.name == "item").map(|item| {
                let index = down(item, "vectorelement/inheritedindex")
                    .and_then(|one| one.text.parse().ok());
                let mut own =
                    index.and_then(|index: usize| found.get(index)).cloned().unwrap_or_default();
                let fields = item.children.iter().filter(|one| !one.text.is_empty());
                own.extend(fields.map(|one| (one.name.clone(), one.text.clone())));
                own
            });
            found = items.collect();
        }
        found
    }

    /// The same with the lists inside of the items, which go on from those of that item.
    pub fn whole_items(&self, path: &str) -> Vec<Node> {
        let lists = self.all(path).rev().filter_map(|level| down(level, path));
        lists.fold(Vec::new(), |found, list| gone_on(list, &found))
    }

    /// The names of the regions that it belongs to, each once.
    pub fn regions(&self) -> Vec<String> {
        let mut found: Vec<String> = Vec::new();
        for id in self.value("building/associatedregions").split(';') {
            if let Some(name) = self.reader.regions.get(id.trim())
                && !name.is_empty()
                && !found.contains(name)
            {
                found.push(name.clone());
            }
        }
        found
    }

    /// The names of the assets that the list at *path* has in *field*, each once.
    pub fn names(&self, path: &str, field: &str) -> String {
        let mut found: Vec<String> = Vec::new();
        for item in self.items(path) {
            let name = item.get(field).map_or(String::new(), |guid| self.name_of(guid));
            if !name.is_empty() && !found.contains(&name) {
                found.push(name);
            }
        }
        found.join(", ")
    }

    /// The amounts in the list at *path*. What costs nothing is left out.
    pub fn goods(&self, path: &str, field: &str) -> Vec<Good> {
        let good = |item: &Item| {
            let guid = item.get(field)?;
            let amount: f64 = item.get("amount")?.parse().ok().filter(|&amount| amount != 0.0)?;
            let name = Some(self.name_of(guid)).filter(|name| !name.is_empty())?;
            let icon = self.reader.kept(&self.reader.icons, guid, |entry| entry.value(ICON));
            Some(Good { amount: shown(amount), name, icon })
        };
        self.items(path).iter().filter_map(good).collect()
    }
}

/// "20 Coins, 5 Bricks"
pub(super) fn in_words(goods: &[Good]) -> String {
    goods.iter().map(|one| format!("{} {}", one.amount, one.name)).collect::<Vec<_>>().join(", ")
}

/// A number with at most ten digits, its thousands apart.
pub(super) fn shown(number: f64) -> String {
    const DIGITS: i32 = 10;
    if number == 0.0 || !number.is_finite() {
        return if number == 0.0 { "0".into() } else { number.to_string() };
    }
    let rounded = format!("{number:.*e}", DIGITS as usize - 1);
    let (digits, power) = rounded.split_once('e').unwrap_or((&rounded, "0"));
    let power: i32 = power.parse().unwrap_or(0);
    let trimmed = |text: &str| {
        if text.contains('.') {
            text.trim_end_matches('0').trim_end_matches('.').to_string()
        } else {
            text.into()
        }
    };
    if !(-4..DIGITS).contains(&power) {
        let sign = if power < 0 { '-' } else { '+' };
        return format!("{}e{sign}{:02}", trimmed(digits), power.abs());
    }
    let text = trimmed(&format!("{number:.*}", (DIGITS - 1 - power) as usize));
    let (sign, text) = text.strip_prefix('-').map_or(("", text.as_str()), |rest| ("-", rest));
    let (whole, part) =
        text.split_once('.').map_or((text, None), |(whole, part)| (whole, Some(part)));
    let mut found = String::from(sign);
    for (at, digit) in whole.chars().enumerate() {
        if at > 0 && (whole.len() - at) % 3 == 0 {
            found.push(',');
        }
        found.push(digit);
    }
    part.map_or(found.clone(), |part| format!("{found}.{part}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_easy_to_read() {
        let all = [0.0, 5.0, 1234.5, -1_234_567.0, 0.1 + 0.2, 1e10, 0.00001, 123_456.789_01];
        let words = ["0", "5", "1,234.5", "-1,234,567", "0.3", "1e+10", "1e-05", "123,456.789"];
        assert_eq!(all.map(shown), words);
    }

    #[test]
    fn a_text_loses_its_markup() {
        assert_eq!(bare("A &lt;b&gt;big&lt;/b&gt;  house & <br/>garden"), "A big house & garden");
    }

    #[test]
    fn the_way_goes_through_the_first_that_has_it() {
        let node = Node::read("<A><B>1</B></A><A><C><D>2</D></C></A>");
        assert_eq!(down(&node, "a/c/d").map(|one| one.text.as_str()), Some("2"));
        assert_eq!(down(&node, "a/d"), None);
    }
}
