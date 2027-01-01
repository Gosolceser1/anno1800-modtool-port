//! The places that a .fc sends its people to and does not have itself: for authors of mods
//! (`style_report`). A walk to such a place ends where it began (`script`).
use std::collections::BTreeSet;

use super::document::{Element, Loop, Places, loops, tree};
use super::script::{SPLINE, WALK};
use crate::game::Which;

/// The place that a walk is sent to, or the way that it takes, when it has a name that is not there.
fn of_element(own: &Element, places: &Places, which: Which, found: &mut BTreeSet<String>) {
    let mut wants = |name: &str, is_there: bool| {
        if !name.is_empty() && !is_there {
            found.insert(name.to_owned());
        }
    };
    if own.kind == SPLINE {
        let name = own.text("splinename");
        wants(name, places.splines.contains_key(name));
    }
    // Anno 117 can name a group by its number instead.
    let has_group =
        which == Which::Anno117 && own.list("dummygroup").first().is_some_and(|depth| *depth != -1);
    if own.kind == WALK && !has_group {
        let name = own.text("targetdummy");
        wants(name, places.dummies.contains_key(name));
    }
    let steps = own.branches.iter().flat_map(|own| &own.1).chain(&own.elements);
    steps.for_each(|own| of_element(own, places, which, found));
}

fn of_loop(own: &Loop, places: &Places, which: Which, found: &mut BTreeSet<String>) {
    // A group can count from any number, and one of the two names is enough.
    let has_place = own.starts().any(|name| places.count(name) > 0);
    if !has_place && places.start(own, 0).is_none() {
        found.extend(own.starts().filter(|own| !own.is_empty()).map(String::from));
    }
    own.elements.iter().for_each(|own| of_element(own, places, which, found));
}

/// The names in the .fc file *raw*, by name. None: it cannot be read.
pub fn unmet(raw: &[u8], which: Which) -> Option<Vec<String>> {
    let root = tree(raw)?;
    let places = Places::of(&root);
    let mut found = BTreeSet::new();
    loops(&root, &places).iter().for_each(|own| of_loop(own, &places, which, &mut found));
    Some(found.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Game;

    #[test]
    fn a_place_that_is_not_there_is_told() {
        let step = |kind: i64, name: &str, to: &str| {
            format!("<i><ElementType>{kind}</ElementType><{name}>{to}</{name}></i>")
        };
        let steps = [
            step(WALK, "TargetDummy", "door"),
            step(WALK, "TargetDummy", "gone"),
            step(SPLINE, "SplineName", "way"),
            step(SPLINE, "SplineName", "lost_way"),
        ];
        let raw = format!(
            "<DummyRoot><Groups><i><Name>all</Name><Dummies><i><Name>door</Name></i></Dummies></i>\
             </Groups></DummyRoot><SplineData><k>way</k><v><ControlPoints><i><x>1</x></i>\
             </ControlPoints></v></SplineData><FeedbackDefinition><FeedbackConfigs><i>\
             <SequenceDefinitions><i><Loop0><DefaultState><DummyName>nowhere</DummyName>\
             </DefaultState><ElementContainer><Elements>{}</Elements></ElementContainer></Loop0>\
             </i></SequenceDefinitions></i></FeedbackConfigs></FeedbackDefinition>",
            steps.concat()
        );
        let own = unmet(raw.as_bytes(), Which::Anno1800).unwrap();
        assert_eq!(own, ["gone", "lost_way", "nowhere"]);
    }

    #[test]
    #[ignore = "needs the games"]
    fn how_often_the_games_do_it_themselves() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(std::path::Path::new(folder)).unwrap();
            let entries = game.archives().iter().flat_map(|own| &own.entries);
            let all: BTreeSet<&String> =
                entries.map(|own| &own.name).filter(|own| own.ends_with(".fc")).collect();
            let (mut unread, mut told) = (0, Vec::new());
            for name in &all {
                match game.bytes(name).ok().and_then(|own| unmet(&own, game.which)) {
                    None => unread += 1,
                    Some(own) if own.is_empty() => {}
                    Some(own) => told.push((name, own)),
                }
            }
            println!("{:?}: {} .fc, {unread} unread, {} told", game.which, all.len(), told.len());
            told.iter().take(25).for_each(|own| println!("  {}: {:?}", own.0, own.1));
            assert!(all.len() > 100);
        }
    }
}
