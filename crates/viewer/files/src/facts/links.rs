//! Which buildings make what a building needs, and which need what it makes.
//!
//! Only buildings that a production chain or the building menu of the game lists count: assets.xml also has test
//! buildings that make the same goods.
use std::collections::{BTreeSet, HashMap, HashSet};

use super::entry::Entry;
use super::{INPUTS, LOOKS, OUTPUTS};
use crate::assets;

/// Both games have both templates.
const LISTS: [&[u8]; 2] = [b"ProductionChain", b"ConstructionCategory"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub name: String,
    pub cfg: String,
}

/// What one building does with goods.
pub(super) struct Works {
    name: String,
    cfg: String,
    needs: HashSet<String>,
    makes: HashSet<String>,
    regions: HashSet<String>,
}

impl Works {
    pub fn of(entry: &Entry, name: &str) -> Self {
        let products = |list| {
            entry
                .items(list)
                .iter()
                .map(|one| one.get("product").cloned().unwrap_or_default())
                .collect()
        };
        let looks = entry.items(LOOKS);
        Self {
            name: name.into(),
            cfg: looks.first().and_then(|one| one.get("filename")).cloned().unwrap_or_default(),
            needs: products(INPUTS),
            makes: products(OUTPUTS),
            regions: entry.regions().into_iter().collect(),
        }
    }

    pub fn is_idle(&self) -> bool {
        self.needs.is_empty() && self.makes.is_empty()
    }
}

/// The buildings that a list of the game names.
pub(super) fn offered(raw: &[u8], entries: &[assets::Entry]) -> BTreeSet<i64> {
    let own = entries.iter().filter(|one| {
        LISTS.contains(&&raw[one.template_start as usize..one.template_end as usize])
    });
    let texts = own.map(|one| {
        String::from_utf8_lossy(&raw[one.start as usize..one.end as usize]).into_owned()
    });
    let numbers = |text: String| {
        let all = text
            .split("<Building>")
            .skip(1)
            .filter_map(|rest| rest.split_once("</Building>")?.0.parse().ok());
        all.collect::<Vec<i64>>()
    };
    texts.flat_map(numbers).collect()
}

pub(super) fn of(
    guid: i64,
    known: &HashMap<i64, Works>,
    offered: &BTreeSet<i64>,
) -> Vec<(&'static str, Vec<Link>)> {
    let own = &known[&guid];
    let others =
        || offered.iter().filter(|&&other| other != guid).filter_map(|other| known.get(other));
    let from = others().filter(|other| !other.makes.is_disjoint(&own.needs)).collect();
    let to = others().filter(|other| !other.needs.is_disjoint(&own.makes)).collect();
    let found = [("Gets goods from", near(own, from)), ("Sends goods to", near(own, to))];
    found.into_iter().filter(|(_, links)| !links.is_empty()).collect()
}

/// Those that share a region with *own*, else all; each name once.
fn near(own: &Works, all: Vec<&Works>) -> Vec<Link> {
    let is_near = |other: &&&Works| !other.regions.is_disjoint(&own.regions);
    let near: Vec<&Works> = all.iter().filter(is_near).copied().collect();
    let mut found: Vec<Link> = Vec::new();
    for other in if near.is_empty() { all } else { near } {
        let is_known = found.iter().any(|one| one.name == other.name);
        if !other.name.is_empty() && other.name != own.name && !is_known {
            found.push(Link { name: other.name.clone(), cfg: other.cfg.clone() });
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goods_come_from_buildings_nearby() {
        let set = |all: &[&str]| all.iter().map(|one| one.to_string()).collect::<HashSet<_>>();
        let works = |name: &str, needs: &[&str], makes: &[&str], region: &str| Works {
            name: name.into(),
            cfg: format!("{name}.cfg"),
            needs: set(needs),
            makes: set(makes),
            regions: set(&[region]),
        };
        let known = HashMap::from([
            (1, works("Bakery", &["flour"], &["bread"], "old")),
            (2, works("Mill", &["grain"], &["flour"], "old")),
            (3, works("Far mill", &["grain"], &["flour"], "new")),
            (4, works("Test mill", &[], &["flour"], "old")),
            (5, works("Far market", &["bread"], &[], "new")),
        ]);
        let found = of(1, &known, &BTreeSet::from([1, 2, 3, 5]));
        let link = |name: &str| Link { name: name.into(), cfg: format!("{name}.cfg") };
        assert_eq!(
            found,
            [("Gets goods from", vec![link("Mill")]), ("Sends goods to", vec![link("Far market")])]
        );
    }
}
