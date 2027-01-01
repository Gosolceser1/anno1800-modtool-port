//! What an asset has from others: an asset names its base, and has what it does not say itself from there. Both games.
use std::collections::{HashMap, HashSet};

use crate::assets::{self, Entry, Reading, Wanted};
use crate::catalogue;
use crate::cfg::{Node, resolved};
use crate::game::Game;
use crate::parts::gather;
use crate::ships::{down, merged};

const TEMPLATE: &[u8] = b"<Template>";

/// The assets by their numbers; each is read when it is asked for.
pub(crate) struct Assets<'a> {
    text: &'a [u8],
    entries: HashMap<i64, Entry>,
    /// The numbers in the order of assets.xml.
    order: Vec<i64>,
    /// Those that have the tag themselves.
    tagged: HashSet<i64>,
    read: HashMap<i64, Node>,
}

/// The files of the items of a *list* in their order; "" for one without a file.
fn items(list: Option<&Node>) -> Vec<String> {
    let items = list.into_iter().flat_map(|own| &own.children).filter(|own| own.name == "item");
    let file = |own: &Node| {
        Some(own.value("filename")).filter(|own| !own.is_empty()).map(|own| resolved("", own))
    };
    items.map(|own| file(own).unwrap_or_default()).collect()
}

impl<'a> Assets<'a> {
    /// The looks of the asset that a *line* begins with: the list of its own (`Object/Variations`), then that of each of its
    /// skins (`SkinVariations`). The number of a building's look counts in the one that is used: 0x140c0d0c0, 0x140ca60e0,
    /// read by `checks`, 2026-12-28.
    pub fn looks(&mut self, line: &[i64]) -> Vec<Vec<String>> {
        let own = self.first(line, |own| items(down(own, &["values", "object", "variations"])));
        let skins = |own: &Node| {
            let mut found = Vec::new();
            gather(own, "skinassetguid", &mut found);
            found.iter().filter_map(|own| own.text.parse::<i64>().ok()).collect()
        };
        let skins = self.first(line, skins);
        let of = |own: &Node| items(down(own, &["values", "skin", "skinvariations"]));
        let skins = skins.into_iter().map(|own| self.node(own).map(of).unwrap_or_default());
        std::iter::once(own).chain(skins.collect::<Vec<_>>()).collect()
    }

    /// *tag* is what somebody looks for, as it stands in the *text* of assets.xml. None: not readable.
    pub fn read(text: &'a [u8], tag: &[u8]) -> Option<Self> {
        let all = assets::entries(text, &Wanted::new(b"", tag)?, Reading::Bytes)?;
        Some(Self {
            text,
            order: all.iter().map(|own| own.guid).collect(),
            tagged: all.iter().filter(|own| own.tags != 0).map(|own| own.guid).collect(),
            entries: all.into_iter().map(|own| (own.guid, own)).collect(),
            read: HashMap::new(),
        })
    }

    /// Count among the ones with the tag those for which their template *speaks* by what it says there: *usual*.
    pub fn with_templates(
        &mut self,
        usual: &HashMap<String, Node>,
        speaks: impl Fn(&Node) -> bool,
    ) {
        let templates = usual.iter().filter(|own| speaks(own.1)).map(|own| &own.0[..]);
        let templates: HashSet<&str> = templates.collect();
        let is_of = |own: &Entry| {
            let text = &self.text[own.start as usize..own.end as usize];
            let at = text.windows(TEMPLATE.len()).position(|own| own == TEMPLATE)? + TEMPLATE.len();
            let end = text[at..].iter().position(|&own| own == b'<')?;
            Some(templates.contains(std::str::from_utf8(&text[at..at + end]).ok()?.trim()))
        };
        let own = self.entries.iter().filter(|own| is_of(own.1).unwrap_or(false));
        self.tagged.extend(own.map(|own| *own.0));
    }

    /// The assets that have the tag, or have it from another, each with all that it has something from (`line`).
    pub fn with_tag(&self) -> Vec<Vec<i64>> {
        let lines = self.order.iter().map(|own| self.line(*own));
        lines.filter(|line| line.iter().any(|own| self.tagged.contains(own))).collect()
    }

    /// *guid*, its base, the base of that, and so on.
    pub fn line(&self, guid: i64) -> Vec<i64> {
        let (mut line, mut next) = (Vec::new(), guid);
        while let Some(own) = self.entries.get(&next).filter(|_| !line.contains(&next)) {
            line.push(next);
            next = own.base;
        }
        line
    }

    pub fn node(&mut self, guid: i64) -> Option<&Node> {
        let own = self.entries.get(&guid)?;
        let text = &self.text[own.start as usize..own.end as usize];
        Some(self.read.entry(guid).or_insert_with(|| Node::read(&String::from_utf8_lossy(text))))
    }

    /// What the first of that *line* says that says something.
    pub fn first<T>(&mut self, line: &[i64], says: impl Fn(&Node) -> Vec<T>) -> Vec<T> {
        let mut all = line.iter().filter_map(|&own| Some(says(self.node(own)?)));
        all.find(|own| !own.is_empty()).unwrap_or_default()
    }

    /// What the assets of that *line* and their template say at *path*, below their values. *usual*: `usual` of that
    /// *path*. None: none of them says anything there.
    pub fn whole(
        &mut self,
        line: &[i64],
        path: &[&str],
        usual: &HashMap<String, Node>,
    ) -> Option<Node> {
        let template = |own: &Node| {
            Vec::from_iter(Some(own.value("template").to_owned()).filter(|own| !own.is_empty()))
        };
        let template = self.first(line, template);
        let mut whole = template.first().and_then(|own| usual.get(own)).cloned();
        for &own in line.iter().rev() {
            let own = self.node(own).and_then(|own| down(own.child("values")?, path));
            whole = merged(whole.as_ref(), own);
        }
        whole
    }
}

/// properties.xml, for `default`. None: not readable.
pub(crate) fn defaults(game: &Game) -> Option<Node> {
    let text = game.bytes(catalogue::sources(game.which).properties).ok()?;
    Some(Node::read(&String::from_utf8_lossy(&text)))
}

/// What `defaults` say of *name* where nobody says anything. *group*: "defaultvalues", or "defaultcontainervalues" for
/// what an entry of a list has.
pub(crate) fn default<'a>(node: &'a Node, group: &str, name: &str) -> Option<&'a Node> {
    let own =
        || node.children.iter().filter(|own| own.name == group).find_map(|own| own.child(name));
    own().or_else(|| node.children.iter().find_map(|own| default(own, group, name)))
}

/// What the templates of a game say at *path*, below their properties, by their names. None: not readable.
pub(crate) fn usual(game: &Game, path: &[&str]) -> Option<HashMap<String, Node>> {
    fn walk(node: &Node, path: &[&str], found: &mut HashMap<String, Node>) {
        for one in &node.children {
            if one.name != "template" {
                walk(one, path, found);
            } else if let Some(own) = one.child("properties").and_then(|own| down(own, path)) {
                found.insert(one.value("name").into(), own.clone());
            }
        }
    }
    let text = game.bytes(catalogue::sources(game.which).templates).ok()?;
    let mut found = HashMap::new();
    walk(&Node::read(&String::from_utf8_lossy(&text)), path, &mut found);
    Some(found)
}

/// The .cfg files of an *asset*, as they stand there.
pub(crate) fn files(asset: &Node, game: &Game) -> Vec<String> {
    let mut found = Vec::new();
    catalogue::files(asset, game, &mut found);
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_asset_has_what_its_base_has() {
        let one = |guid: i64, base: &str, inside: &str| {
            format!(
                "<Asset>{base}<Values><Standard><GUID>{guid}</GUID></Standard>{inside}</Values></Asset>"
            )
        };
        let base = |own: i64| format!("<BaseAssetGUID>{own}</BaseAssetGUID>");
        let all = [
            one(1, "", "<Gun>a</Gun>"),
            one(2, &base(1), ""),
            one(3, &base(2), "<Gun>b</Gun>"),
            one(4, "", ""),
            one(5, &base(6), ""),
            one(6, &base(5), ""), // in a ring: nobody ends in it
        ];
        let text = all.concat();
        let mut own = Assets::read(text.as_bytes(), b"<Gun>").unwrap();
        let lines = own.with_tag();
        assert_eq!(lines, [vec![1], vec![2, 1], vec![3, 2, 1]]);
        let gun = |own: &Node| own.find("gun").map(|own| own.text.clone()).into_iter().collect();
        assert_eq!(
            lines.iter().map(|line| own.first(line, gun)).collect::<Vec<_>>(),
            [["a"], ["a"], ["b"]]
        );
    }
}
