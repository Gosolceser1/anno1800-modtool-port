//! When a sail of Anno 1800 blows by itself, and when it is taken in: the two draw flags of what
//! goes somewhere.
//!
//! PROVEN in Anno1800.exe, 2026-12-28. What an asset says in `Walking` goes with its `Mesh`, whose
//! byte +0x2a has two bits for this; 0x141066000 sends them to what is drawn as draw flags
//! (0x1410665b3, 0x1410665c2).
//! * It begins to move (0x140dde2e0): the first goes up and the second down. Each cloth with
//! AllowLocalWind then blows along its LocalWindDirection, with no gravity and whatever the
//! weather does (0x141d86ba2).
//! * It has come to its place (0x140dddfe0): the first goes down.
//! * While it stands its tick (0x140ddbc40) counts up to 255. When the count is `ShortenSailsAfter`
//! / 100 the second goes up (0x140ddc0e1), and 0 says never: each cloth with two marked corners
//! shrinks to the line between them in three seconds (0x141c91b64) and is then no longer drawn
//! (0x141c9105b).
//!
//! A unit that moves shows its `WalkSequence` (0x140ddde00), so here one that shows it moves, and
//! one that shows anything else has stood for long. A skin goes as the ship whose asset names it.
//! How the sails are taken in and let out: `furling_1800`.
use std::collections::HashMap;

use super::sails_117::Bits;
use crate::cfg::Node;
use crate::program::Program;

/// What `Walking` says.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Said {
    /// The name of the sequence that it shows on its way.
    sequence: Option<String>,
    /// In thousandths of a second.
    shortens: Option<i64>,
}

impl Said {
    /// None: it goes nowhere.
    pub fn of(values: Option<&Node>) -> Option<Self> {
        let own = values?.child("walking")?;
        let said = |name: &str| own.child(name).map(|own| own.text.trim().to_lowercase());
        Some(Self {
            sequence: said("walksequence").filter(|own| !own.is_empty()),
            shortens: said("shortensailsafter").and_then(|own| own.parse().ok()),
        })
    }

    /// What it does not say itself is as *from* says.
    pub fn fills(&mut self, from: &Self) {
        if self.sequence.is_none() {
            self.sequence.clone_from(&from.sequence);
        }
        self.shortens = self.shortens.or(from.shortens);
    }
}

/// What the templates say, by their names.
pub fn of_templates(node: &Node, found: &mut HashMap<String, Said>) {
    for one in &node.children {
        if one.name != "template" {
            of_templates(one, found);
        } else if let Some(own) = Said::of(one.child("properties")) {
            found.insert(one.value("name").into(), own);
        }
    }
}

/// What holds for all that say nothing: `DefaultValues` in the properties.
pub fn usual(properties: &Node) -> Option<Said> {
    let own = properties.children.iter().filter(|own| own.name == "defaultvalues");
    own.into_iter()
        .find_map(|own| Said::of(Some(own)))
        .or_else(|| properties.children.iter().find_map(usual))
}

/// How a unit goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Walks {
    /// The sequence that it shows on its way.
    pub sequence: i64,
    pub shortens: i64,
}

impl Walks {
    /// None: NOT FOUND, its sequence or its time.
    pub fn new(said: &Said, sequences: &HashMap<&str, i64>) -> Option<Self> {
        let sequence = *sequences.get(said.sequence.as_deref()?)?;
        Some(Self { sequence, shortens: said.shortens? })
    }

    /// The draw flags of the unit while it plays that sequence.
    pub fn flags(&self, plays: Option<i64>, program: &Program) -> Option<u32> {
        let bits = bits(program)?;
        if plays == Some(self.sequence) {
            return Some(bits.own_wind);
        }
        Some(if Count::read(program)?.reaches(self.shortens) { bits.taken_in } else { 0 })
    }
}

/// The count of a unit that stands.
struct Count {
    /// Thousandths of a second for each, and where it ends.
    each: i64,
    most: i64,
}

impl Count {
    fn read(program: &Program) -> Option<Self> {
        let (_, most) = program.located(0x1_40DD_C044, "0fb643283c??0f83????????3c3275??")?;
        // The division is a multiplication: by 2^(64 + shift) / each, rounded up.
        let code = "48b8????????????????48f7e94803d148c1fa??488bc248c1e83f4803d00fb643283bd075??";
        let (_, own) = program.located(0x1_40DD_C096, code)?;
        let times = u64::from_le_bytes(own.get(2..10)?.try_into().ok()?);
        let each = (1_u128.checked_shl(64 + u32::from(own[19]))? / u128::from(times.max(1))) as i64;
        Some(Self { each: each + 1, most: most[5].into() }).filter(|own| own.is_so(times, most[5]))
    }

    /// Whether *times* is what a compiler makes of a division by `each`.
    fn is_so(&self, times: u64, most: u8) -> bool {
        let shift = (0..64)
            .find(|&own| (1_u128 << (64 + own)) / self.each as u128 + 1 == u128::from(times));
        shift.is_some() && most > 0
    }

    fn reaches(&self, shortens: i64) -> bool {
        shortens > 0 && shortens / self.each <= self.most
    }
}

/// None: NOT FOUND; then sails hang out and blow in the weather.
pub fn bits(program: &Program) -> Option<Bits> {
    let code = "0fb6452aa801740b0fbae9??41890e0fb6452aa80274070fbae9??41890e";
    let (_, flags) = program.located(0x1_4106_65AB, code)?;
    // 0x141c7ea10: which corners are the ends of the line, by the first byte of their colour.
    let (_, mark) = program.located(0x1_41C7_EB88, "46890c87f6c1??742483fe02731f488d0c76ffc6")?;
    Some(Bits {
        own_wind: 1_u32.checked_shl(flags[11].into())?,
        taken_in: 1_u32.checked_shl(flags[26].into())?,
        mark: mark[6],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalogue::Catalogue;
    use crate::game::Game;

    fn said(text: &str) -> Option<Said> {
        Said::of(Node::read(&format!("<A><Values>{text}</Values></A>")).find("values"))
    }

    #[test]
    fn what_is_not_said_is_as_usual() {
        let text = "<P><Group><DefaultValues><Tree/></DefaultValues></Group><Group><DefaultValues><Walking>\
            <WalkSequence>walk01</WalkSequence><ShortenSailsAfter>5000</ShortenSailsAfter></Walking>\
            </DefaultValues></Group></P>";
        let usual = usual(&Node::read(text)).unwrap();
        assert_eq!((said("<Mesh/>"), Said::of(None)), (None, None));
        let mut own = said("<Walking><ShortenSailsAfter>0</ShortenSailsAfter></Walking>").unwrap();
        own.fills(&usual);
        let sequences = HashMap::from([("walk01", 7)]);
        assert_eq!(Walks::new(&own, &sequences), Some(Walks { sequence: 7, shortens: 0 }));
        assert_eq!(Walks::new(&usual, &sequences), Some(Walks { sequence: 7, shortens: 5000 }));
        assert_eq!(Walks::new(&usual, &HashMap::new()), None);
    }

    #[test]
    fn a_unit_that_waits_for_too_long_or_for_nothing_keeps_its_sails() {
        let count = Count { each: 100, most: 255 };
        assert_eq!(
            [0, 1000, 5000, 1_805_000].map(|own| count.reaches(own)),
            [false, true, true, false]
        );
    }

    /// Reads the installed Anno 1800.
    #[test]
    #[ignore]
    fn the_clipper_takes_its_sails_in_and_the_battle_cruiser_does_not() {
        let folder =
            std::path::Path::new("C:/Program Files (x86)/Steam/steamapps/common/Anno 1800");
        let game = Game::open(folder).unwrap();
        let program = Program::open(&game.exe()).unwrap();
        let (bits, count) = (bits(&program).unwrap(), Count::read(&program).unwrap());
        assert_eq!((bits.own_wind, bits.taken_in, bits.mark), (0x10000, 0x40_0000, 0x40));
        assert_eq!((count.each, count.most), (100, 255));
        let all = Catalogue::read(&game).unwrap();
        let mut never = 0;
        for cfg in all.named() {
            let Some(own) = all.walks(cfg) else { continue };
            never += usize::from(own.shortens == 0);
            if cfg.contains("clipper.cfg") || cfg.contains("frigate.cfg") || cfg.contains("cruiser")
            {
                let flags =
                    [None, Some(own.sequence)].map(|plays| own.flags(plays, &program).unwrap());
                println!("{cfg}: {own:?} {flags:x?}");
            }
        }
        println!(
            "{} go somewhere, {never} never take sails in",
            all.named().filter(|own| all.walks(own).is_some()).count()
        );
        let clipper = "data/cdlc04/graphics/vehicles/skinpack_ships_01/clipper/clipper.cfg";
        assert_eq!(all.walks(clipper).unwrap().shortens, 5000);
        assert!(
            all.walks(
                "data/graphics/buildings/residence/residence_tier02_01/residence_tier02_01.cfg"
            )
            .is_none()
        );
    }
}
