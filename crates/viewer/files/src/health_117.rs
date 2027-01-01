//! Which condition bit a building of Anno 117 has up by its health, as assets.xml lists it for each: a villa or tower
//! shows its walls whole with the first, and with the others how they fall to pieces.
//!
//! Anno117.exe 0x14ff80a70: only with one `UsedRuinStateBehavior`; the health is the share that is left, 1 for what
//! was never hit; 0x143730100 picks the entry of `DamagedRenderConditions`; then its bit goes up (+0x14 of the object)
//! and that of the entry before it down. The object hands them (0x15006e8b0) on to the files inside its
//! own unchanged (0x14232ca0e), as `State::under` does.
use std::collections::{HashMap, HashSet};

use crate::assets::{self, Entry, Reading, Wanted};
use crate::catalogue;
use crate::cfg::Node;
use crate::game::{Game, Which};
use crate::parts::gather;
use crate::placed;
use crate::program::Program;

const LIST: &str = "damagedrenderconditions";
const BEHAVIOR: &str = "usedruinstatebehavior";
const TAG: &[u8] = b"<DamagedRenderConditions";
const NO_LIST: i64 = -1;

/// Which behaviour it must be and the health of what was never hit: `cmp word ptr [rax+40h], ??` and
/// `vmovss xmm0, [??]` before the look whether the object can be hit.
const WHOLE: (u64, &str) = (
    0x1_4FF8_0AA5,
    "66 83 78 40 ?? 74 0e c6 83 f2 00 00 00 00 48 83 c4 28 5e 5b c3 48 8b 53 08 \
     c5 fa 10 05 ?? ?? ?? ?? f6 82 b4 00 00 00 01",
);
/// The names of the behaviours: `lea r14, [??]`, and the one with the number ebx.
const NAMES: (u64, &str) =
    (0x1_428D_BCEB, "4c 8d 35 ?? ?? ?? ?? 48 63 c3 49 8b 0c c6 48 8b c7 0f 1f 40 00 48 ff c0");
/// The pick: the first entry, then each whose limit is neither below the health nor above the last one's.
const PICK: (u64, &str) = (
    0x1_4373_0147,
    "66 85 c9 74 10 c5 fa 10 00 c5 f8 2f c6 72 0e c5 f8 2f c8 72 08 0f b7 48 04 c5 fa 10 08 \
     48 83 c0 08 48 3b c2 75 da",
);
/// The bit: `1 << (number - 1)`, the number by the name of the condition.
const RAISES: (u64, &str) = (
    0x1_4FF8_0BFA,
    "48 0f bf c1 41 8b 8c 80 dc 00 00 00 ff c9 c4 c2 71 f7 c6 8b 4e 14 85 c1 75 11 09 c8",
);

/// One entry of the list: up to which health, and the name of the condition.
type Limit = (Option<f64>, String);

/// What the exe says.
struct Rule {
    behavior: String,
    /// The health of an object that was never hit.
    unhurt: f64,
}

impl Rule {
    fn read(program: &Program) -> Option<Self> {
        let (at, code) = program.located(WHOLE.0, WHOLE.1)?;
        let way = i32::from_le_bytes(code.get(29..33)?.try_into().ok()?);
        let unhurt = program.exactly((at + 33).checked_add_signed(way.into())?)?;
        let number = u64::from(*code.get(4)?);
        let (at, code) = program.located(NAMES.0, NAMES.1)?;
        let way = i32::from_le_bytes(code.get(3..7)?.try_into().ok()?);
        let names = (at + 7).checked_add_signed(way.into())?;
        let name = u64::from_le_bytes(program.exactly(names + 8 * number)?);
        program.located(PICK.0, PICK.1)?;
        program.located(RAISES.0, RAISES.1)?;
        Some(Self { behavior: program.text(name)?, unhurt: f32::from_le_bytes(unhurt).into() })
    }

    /// The condition of an object that was never hit. An entry without a limit has the limit 0: a fresh one is
    /// filled with nothing before it is read (0x14295e38f; esi is 0 there). So it is never above the health of what is whole.
    fn pick<'a>(&self, limits: &'a [Limit]) -> Option<&'a str> {
        let ((first, name), others) = limits.split_first()?;
        let unsaid = |own: &Option<f64>| own.unwrap_or_default();
        let (mut last, mut name) = (unsaid(first), name);
        for (limit, own) in others {
            let limit = unsaid(limit);
            if limit >= self.unhurt && last >= limit {
                (last, name) = (limit, own);
            }
        }
        Some(name)
    }
}

/// What an asset says itself; what it does not say, its base does.
#[derive(Default)]
struct Said {
    behavior: Option<String>,
    limits: Option<Vec<Limit>>,
}

impl Said {
    fn of(asset: &Node) -> Self {
        let (mut lists, mut behaviors) = (Vec::new(), Vec::new());
        gather(asset, LIST, &mut lists);
        gather(asset, BEHAVIOR, &mut behaviors);
        let limits = lists.first().map(|list| {
            let items = list.children.iter().filter(|own| own.name == "item");
            items
                .map(|own| {
                    let name = own.value("rendercondition").to_lowercase();
                    (own.number("equalorbelowhealth"), name)
                })
                .collect()
        });
        Self { behavior: behaviors.first().map(|own| own.text.clone()), limits }
    }
}

/// The assets with a list and those whose base has one, with the number of the asset that has it.
fn listed(entries: &[Entry]) -> Vec<(&Entry, i64)> {
    let by_number: HashMap<i64, &Entry> = entries.iter().map(|own| (own.guid, own)).collect();
    let owner = |own: &Entry| {
        let mut one = own;
        // Bases can go round in a circle: an entry without a number is its own.
        let mut seen = HashSet::new();
        while seen.insert(one.guid) {
            if one.tags != 0 {
                return one.guid;
            }
            match by_number.get(&one.base) {
                Some(base) => one = base,
                None => break,
            }
        }
        NO_LIST
    };
    entries.iter().map(|own| (own, owner(own))).filter(|own| own.1 != NO_LIST).collect()
}

/// For each .cfg the bit that it has up while its object is whole. Anno 1800 has no such lists: empty.
pub(crate) type Healthy = HashMap<String, u32>;

pub(crate) fn read(game: &Game) -> Result<Healthy, String> {
    if game.which != Which::Anno117 {
        return Ok(Healthy::default());
    }
    let from = catalogue::sources(game.which).assets;
    let text = game.together(from)?;
    let entries = Wanted::new(b"", TAG)
        .and_then(|wanted| assets::entries(&text, &wanted, Reading::Bytes))
        .ok_or_else(|| format!("{from}: not readable"))?;
    let rule = Rule::read(&Program::open(&game.exe())?)
        .ok_or("NOT FOUND, which bit a whole building has up (DamagedRenderConditions)")?;
    let node = |own: &Entry| {
        Node::read(&String::from_utf8_lossy(&text[own.start as usize..own.end as usize]))
    };
    let numbers = placed::numbers_of(game)?;
    let listed = listed(&entries);
    let nodes: HashMap<i64, Node> = listed.iter().map(|own| (own.0.guid, node(own.0))).collect();
    let mut found = Healthy::new();
    for (asset, owner) in listed {
        let (own, base) = (Said::of(&nodes[&asset.guid]), Said::of(&nodes[&owner]));
        if own.behavior.or(base.behavior).as_deref() != Some(&rule.behavior[..]) {
            continue;
        }
        let limits = own.limits.or(base.limits).unwrap_or_default();
        let Some(name) = rule.pick(&limits) else { continue };
        let bit = numbers.iter().find_map(|own| placed::bit(own, name));
        let bit = bit.ok_or_else(|| format!("the number of the condition {name}"))?;
        let mut files = Vec::new();
        catalogue::files(&nodes[&asset.guid], game, &mut files);
        for file in files {
            *found.entry(file).or_default() |= bit;
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(unhurt: f64) -> Rule {
        Rule { behavior: "Animate".into(), unhurt }
    }

    #[test]
    fn a_whole_building_has_the_first_condition() {
        let text = "<Asset><UsedRuinStateBehavior>Animate</UsedRuinStateBehavior>\
            <DamagedRenderConditions>\
            <Item><EqualOrBelowHealth>1</EqualOrBelowHealth><RenderCondition>Common01</RenderCondition></Item>\
            <Item><EqualOrBelowHealth>0.5</EqualOrBelowHealth><RenderCondition>Common02</RenderCondition></Item>\
            <Item><RenderCondition>Common04</RenderCondition></Item>\
            </DamagedRenderConditions></Asset>";
        let own = Said::of(&Node::read(text));
        let limits = own.limits.unwrap();
        assert_eq!(limits.len(), 3);
        assert_eq!(own.behavior.as_deref(), Some("Animate"));
        assert_eq!(rule(1.0).pick(&limits), Some("common01"));
        assert_eq!(rule(0.5).pick(&limits), Some("common02"));
        assert_eq!(rule(0.0).pick(&limits), Some("common04"), "one without a limit has 0");
    }

    #[test]
    fn a_list_comes_from_the_base() {
        let entry = |guid, base, tags| Entry {
            guid,
            start: 0,
            end: 0,
            template_start: 0,
            template_end: 0,
            base,
            section: -1,
            tags,
        };
        let all = [entry(1, -1, 1), entry(2, 1, 0), entry(3, 2, 0), entry(4, 5, 0), entry(5, 4, 0)];
        let found: Vec<_> = listed(&all).into_iter().map(|own| (own.0.guid, own.1)).collect();
        assert_eq!(found, [(1, 1), (2, 1), (3, 1)]);
    }
}
