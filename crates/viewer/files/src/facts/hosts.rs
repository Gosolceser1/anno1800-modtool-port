//! Which objects place a .cfg that assets.xml does not name itself.
//!
//! A building can be made of others: residence_tier04_estate02.cfg of Anno 117, which assets.xml names, places
//! residence_tier04_02.cfg. What the game says about the first is then what there is to say about the second.
use std::collections::{HashMap, HashSet};

use super::{Line, source};
use crate::catalogue::Catalogue;
use crate::game::{Game, Which};

/// The .cfg files that place others, the nearest ones only. Cheap to hand on: it is read once.
#[derive(Clone, Debug, Default)]
pub struct Hosts(std::sync::Arc<HashMap<String, Vec<String>>>);

/// The files that a .cfg places.
fn placed(text: &str, which: Which) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = text;
    // The files do not all write FileName the same way.
    while let Some(at) =
        rest.as_bytes().windows(10).position(|part| part.eq_ignore_ascii_case(b"<filename>"))
    {
        rest = rest.get(at + 10..).unwrap_or("");
        let Some((name, behind)) = rest.split_once('<') else { break };
        let is_closed = behind.get(..10).is_some_and(|end| end.eq_ignore_ascii_case("/filename>"));
        if is_closed && name.trim().to_ascii_lowercase().ends_with(".cfg") {
            let name = source(name.trim(), which);
            if !found.contains(&name) {
                found.push(name);
            }
        }
    }
    found
}

fn index(
    named: &[&str],
    places: &HashMap<String, Vec<String>>,
    which: Which,
) -> HashMap<String, Vec<String>> {
    let mut away: HashMap<String, (usize, Vec<String>)> = HashMap::new();
    for host in named {
        let first = source(host, which);
        let mut level = vec![first.clone()];
        let (mut seen, mut steps) = (HashSet::from([first]), 0);
        while !level.is_empty() {
            steps += 1;
            let mut next = Vec::new();
            for own in level.iter().filter_map(|file| places.get(file)).flatten() {
                if seen.insert(own.clone()) {
                    next.push(own.clone());
                }
            }
            level = next;
            for own in &level {
                let known = away.entry(own.clone()).or_insert((steps, Vec::new()));
                if steps < known.0 {
                    *known = (steps, Vec::new());
                }
                if steps == known.0 {
                    known.1.push(host.to_string());
                }
            }
        }
    }
    away.into_iter().map(|(own, (_, hosts))| (own, hosts)).collect()
}

impl Hosts {
    /// Reads every .cfg of the game: call it once, when it is needed first, and keep it.
    pub fn read(catalogue: &Catalogue, game: &Game) -> Self {
        let texts = game.all(|name| name.ends_with(".cfg"));
        let places = texts.into_iter().filter_map(|(name, bytes)| {
            let found = placed(&String::from_utf8_lossy(&bytes.ok()?), game.which);
            (!found.is_empty()).then_some((name, found))
        });
        let named: Vec<&str> = catalogue.named().collect();
        Self(index(&named, &places.collect(), game.which).into())
    }

    pub(super) fn of(&self, cfg: &str) -> &[String] {
        self.0.get(cfg).map_or(&[], Vec::as_slice)
    }
}

/// The lines about *host*, which the game calls *name*, one of 1 + *others* objects.
pub(super) fn lines(host: &str, name: &str, others: usize) -> Vec<Line> {
    let file = host.rsplit('/').next().unwrap_or(host);
    let more = if others > 0 { format!(" and {others} more") } else { String::new() };
    let line = |label, text, copies: &str| Line { label, text, copies: Some(copies.into()) };
    if name.is_empty() {
        return vec![line("Part of", format!("{file}{more}"), host)];
    }
    vec![line("Part of", format!("{name}{more}"), name), line("Placed by", file.into(), host)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_hosts_count() {
        assert_eq!(
            placed("<FileName> data\\A.cfg </Filename><FILENAME>b.prp</FILENAME>", Which::Anno1800),
            ["data/a.cfg"]
        );
        let places = [("a", vec!["b"]), ("b", vec!["c", "a"]), ("d", vec!["c"])];
        let places = places
            .map(|(own, all)| (own.to_string(), all.into_iter().map(str::to_string).collect()));
        let found = index(&["a", "d"], &HashMap::from(places), Which::Anno1800);
        assert_eq!((&found["b"], &found["c"]), (&vec!["a".to_string()], &vec!["d".to_string()]));
        assert_eq!(found.get("a"), None);
    }
}
