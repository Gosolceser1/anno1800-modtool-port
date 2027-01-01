//! Which look of a thing a .cfg is, and which other things have the same one, as the assets of each game say it:
//! Object/Variations lists the looks of an asset in order, and several assets can list one file.
use std::collections::HashMap;

/// So many of the others are named.
const MOST_NAMES: usize = 1;

/// A .cfg at one of the things that have it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Look {
    /// The first asset of the thing, and how the thing is called.
    pub guid: i64,
    pub name: String,
    /// Which of how many looks of its asset it is, from 1 on; 0: the asset has no list with it.
    pub number: usize,
    pub of: usize,
}

/// By the file; only those of which there is something to tell.
#[derive(Debug, Default)]
pub struct Looks(HashMap<String, Vec<Look>>);

impl Looks {
    pub fn new(all: impl Iterator<Item = (String, Look)>) -> Self {
        let mut found: HashMap<String, Vec<Look>> = HashMap::new();
        for (file, look) in all {
            let own = found.entry(file).or_default();
            match own.iter_mut().find(|one| one.guid == look.guid) {
                // Of the assets of one thing the first with a list says it.
                Some(one) if one.number == 0 => *one = look,
                Some(_) => {}
                None => own.push(look),
            }
        }
        found.retain(|_, own| own.len() > 1 || own.iter().any(|one| one.of > 1));
        Self(found)
    }

    /// What the list says of *file* under the thing that begins with the asset *guid*, as "variation 3 of 10 ·
    /// also Ferns"; "": nothing.
    pub fn told(&self, file: &str, guid: i64) -> String {
        let Some(all) = self.0.get(file) else { return String::new() };
        let Some(own) = all.iter().find(|one| one.guid == guid) else { return String::new() };
        let mut parts = Vec::new();
        if own.of > 1 && own.number > 0 {
            parts.push(format!("variation {} of {}", own.number, own.of));
        }
        let mut others: Vec<&str> = Vec::new();
        for one in all.iter().filter(|one| one.name != own.name) {
            if !others.contains(&one.name.as_str()) {
                others.push(&one.name);
            }
        }
        if !others.is_empty() {
            let more = match others.len().saturating_sub(MOST_NAMES) {
                0 => String::new(),
                more => format!(" and {more} more"),
            };
            others.truncate(MOST_NAMES);
            parts.push(format!("also {}{more}", others.join(", ")));
        }
        parts.join(" · ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(file: &str, guid: i64, name: &str, number: usize, of: usize) -> (String, Look) {
        (file.into(), Look { guid, name: name.into(), number, of })
    }

    #[test]
    fn a_look_tells_its_number_and_who_else_has_it() {
        let own = Looks::new(
            [
                look("grass.cfg", 1, "Forest", 1, 3),
                look("palm.cfg", 1, "Forest", 2, 3),
                look("palm.cfg", 2, "Palm", 1, 1),
                look("fern.cfg", 1, "Forest", 3, 3),
                look("fern.cfg", 3, "Ferns", 1, 1),
                look("fern.cfg", 4, "Ferns", 1, 1),
                look("fern.cfg", 5, "Garden", 0, 0),
                look("mill.cfg", 6, "Mill", 1, 1),
            ]
            .into_iter(),
        );
        assert_eq!(own.told("grass.cfg", 1), "variation 1 of 3");
        assert_eq!(own.told("palm.cfg", 1), "variation 2 of 3 · also Palm");
        assert_eq!(own.told("palm.cfg", 2), "also Forest");
        assert_eq!(own.told("fern.cfg", 1), "variation 3 of 3 · also Ferns and 1 more");
        assert_eq!(own.told("fern.cfg", 3), "also Forest and 1 more"); // the other Ferns are no news
        assert_eq!([own.told("mill.cfg", 6), own.told("palm.cfg", 9)], ["", ""]);
    }

    #[test]
    fn the_first_list_of_a_thing_counts() {
        let all =
            [look("a.cfg", 1, "A", 0, 0), look("a.cfg", 1, "A", 2, 4), look("a.cfg", 1, "A", 1, 9)];
        assert_eq!(Looks::new(all.into_iter()).told("a.cfg", 1), "variation 2 of 4");
    }
}
