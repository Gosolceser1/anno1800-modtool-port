//! Which files are the levels of a mesh.
//!
//! A .cfg or .prp names the finest one, level 0. The file of level 3 has `_lod3.rdm` in place of
//! `_lod0.` and what follows it, and in place of the ending where the name has no `_lod0.`:
//! `wall_lod3.rdm` for `wall_lod0.rdm`, and for `wall.rdm` too (Anno 117 0x14ae67bc0, Anno 1800
//! 0x141e7ec80). The games ask for all five (0x14aff68bb; 0x141e7ee70). Where the finest is not
//! shipped, the finest one that is stands in for it (0x14aff6930; 0x141ed38a8).
use crate::game::Game;

/// How many levels there are beside the finest.
pub const LEVELS: usize = 4;

/// The file of that *level* of what a .cfg or .prp calls *named* (`cfg::resolved`).
pub fn file(named: &str, level: usize) -> String {
    let marked = named.rsplit_once("_lod0.");
    if level == 0 && marked.is_none() {
        return named.into();
    }
    let stem = marked.or_else(|| named.rsplit_once('.')).map_or(named, |own| own.0);
    format!("{stem}_lod{level}.rdm")
}

/// The same for a *mesh* that is shipped and is itself the level *own*.
pub fn beside(mesh: &str, own: usize, level: usize) -> String {
    let low = mesh.to_ascii_lowercase();
    let stem = low.strip_suffix(&format!("_lod{own}.rdm")).filter(|_| own > 0);
    stem.map_or_else(|| file(&low, level), |stem| format!("{stem}_lod{level}.rdm"))
}

/// The level that the end of a name says.
fn number(name: &str) -> Option<usize> {
    let stem = name.rsplit_once('.').map_or(name, |own| own.0);
    let (_, own) = stem.rsplit_once("_lod")?;
    own.parse().ok().filter(|level| own.len() == 1 && *level <= LEVELS)
}

/// Which level a *mesh* is that was found for what a file calls *named*.
pub fn level(named: &str, mesh: &str) -> usize {
    number(mesh).filter(|own| number(named) != Some(*own)).unwrap_or(0)
}

/// The finest level that is shipped of what a file calls *named*, and which it is. None: the games
/// draw nothing.
pub fn finest(game: &Game, named: &str) -> Option<(String, usize)> {
    let own = |level| Some((game.shipped(&file(named, level))?, level));
    (0..=LEVELS).find_map(own).filter(|own| own.0.ends_with(".rdm"))
}

/// The levels of a *mesh* that are shipped, each with its file; *mesh* can be any of them.
pub fn shipped(mesh: &str, has: impl Fn(&str) -> bool) -> Vec<(usize, String)> {
    let low = mesh.to_ascii_lowercase();
    let stem = low.strip_suffix(".rdm").unwrap_or(&low);
    let (stem, own) = match number(&low) {
        Some(_) => (&stem[..stem.len() - "_lod0".len()], None),
        None => (stem, Some(low.clone())),
    };
    let first = [own, Some(format!("{stem}_lod0.rdm")), Some(format!("{stem}.rdm"))];
    let first = first.into_iter().flatten().find(|own| has(own)).map(|own| (0, own));
    let others = (1..=LEVELS).map(|level| (level, format!("{stem}_lod{level}.rdm")));
    first.into_iter().chain(others.filter(|own| has(&own.1))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_without_a_level_has_its_levels_before_the_ending() {
        assert_eq!(file("a/wall_lod0.rdm", 3), "a/wall_lod3.rdm");
        assert_eq!(file("a/wall.fbx", 3), "a/wall_lod3.rdm");
        assert_eq!([0, 0].map(|level| file("a/wall.fbx", level)), ["a/wall.fbx"; 2]);
        // Shipped so: quay_system_01_01_01 of Anno 1800.
        assert_eq!(file("a/quay_lod001.rdm", 1), "a/quay_lod001_lod1.rdm");
        assert_eq!(file("a/hole_lod0_cutout.rdm", 1), "a/hole_lod0_cutout_lod1.rdm");
    }

    #[test]
    fn where_the_finest_is_not_shipped_the_next_ones_count_on() {
        assert_eq!(level("a/crier.fbx", "a/crier_lod1.rdm"), 1);
        assert_eq!(beside("a/Crier_lod1.rdm", 1, 3), "a/crier_lod3.rdm");
        // The file itself names a simpler one: that is its finest, and it has no others.
        assert_eq!(level("a/mast_lod1.fbx", "a/mast_lod1.rdm"), 0);
        assert_eq!(beside("a/mast_lod1.rdm", 0, 1), "a/mast_lod1_lod1.rdm");
        assert_eq!(level("a/quay_lod001.rdm", "b/quay_lod001.rdm"), 0);
    }

    #[test]
    fn all_that_are_shipped_are_found_from_each_of_them() {
        let all =
            ["a/x_lod0.rdm", "a/x_lod2.rdm", "a/y.rdm", "a/y_lod1.rdm", "a/z.rdm", "a/z_lod0.rdm"];
        let of = |mesh: &str| shipped(mesh, |own| all.contains(&own));
        let x = [(0, "a/x_lod0.rdm".to_string()), (2, "a/x_lod2.rdm".into())];
        assert_eq!([of("a/X_lod0.rdm"), of("a/x_lod2.rdm")], [x.clone(), x]);
        let y = [(0, "a/y.rdm".to_string()), (1, "a/y_lod1.rdm".into())];
        assert_eq!([of("a/y.rdm"), of("a/y_lod1.rdm")], [y.clone(), y]);
        assert_eq!(of("a/z.rdm"), [(0, "a/z.rdm".into())]);
        assert_eq!(of("a/none.rdm"), []);
    }
}
