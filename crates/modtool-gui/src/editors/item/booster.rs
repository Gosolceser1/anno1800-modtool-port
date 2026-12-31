//! "Choose boosters" of the Item editor (73059-73235): which residents the
//! item is for and which goods it may offer them.

use modtool_core::autoit::autoit_int;
use modtool_features::editors::{HACIENDA_ARTISTA_HOUSE_FILE, RESIDENT_POPULATION_FILES};

/// Kinds of residents with a label and a checkbox (tourists have none).
pub(crate) const KINDS: usize = 13;
/// Place of each kind in the lists of populations and their houses.
pub(crate) const POPULATION_OF_KIND: [usize; KINDS] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13];
/// Index of the scholars, who have goods of their own.
const SCHOLAR: usize = 5;
/// Extra houses of the game for a kind beside its main house:
/// `(kind, house GUID, file below Temp/Population)`.
const EXTRA_HOUSES: [(usize, &str, &str); 12] = [
    (
        3,
        "601888",
        "601888 [Wolkenkratzer fuer Ingenieure Stufe 1].xml",
    ),
    (
        3,
        "601889",
        "601889 [Wolkenkratzer fuer Ingenieure Stufe 2].xml",
    ),
    (
        3,
        "601890",
        "601890 [Wolkenkratzer fuer Ingenieure Stufe 3].xml",
    ),
    (4, "406", "406 [Skyline Tower].xml"),
    (
        4,
        "601882",
        "601882 [Wolkenkratzer fuer Investoren Stufe 1].xml",
    ),
    (
        4,
        "601883",
        "601883 [Wolkenkratzer fuer Investoren Stufe 2].xml",
    ),
    (
        4,
        "601884",
        "601884 [Wolkenkratzer fuer Investoren Stufe 3].xml",
    ),
    (
        4,
        "601886",
        "601886 [Wolkenkratzer fuer Investoren Stufe 4].xml",
    ),
    (
        4,
        "601891",
        "601891 [Wolkenkratzer fuer Investoren Stufe 5].xml",
    ),
    (
        6,
        "24792",
        "24792 [Hacienda-Unterkuenfte fuer Jornaleros].xml",
    ),
    (7, "24793", "24793 [Hacienda-Unterkuenfte fuer Obreras].xml"),
    (12, "6086", HACIENDA_ARTISTA_HOUSE_FILE),
];

/// `$RESFIELD`: residents per house of the kinds the target list contains.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Residents(pub [Option<i64>; KINDS]);

impl Residents {
    /// `targets` are the traced objects of the target list; a house that is
    /// listed twice counts once (the original counted it twice and called the
    /// selection invalid).
    pub(crate) fn of(targets: &[String], max_of: impl Fn(&str) -> i64) -> Self {
        let mut found = Self::default();
        for (kind, population) in POPULATION_OF_KIND.into_iter().enumerate() {
            let main = RESIDENT_POPULATION_FILES[population];
            let houses = std::iter::once((autoit_int(main), main)).chain(
                EXTRA_HOUSES
                    .iter()
                    .filter(|&&(extra_kind, _, _)| extra_kind == kind)
                    .map(|&(_, guid, file)| (autoit_int(guid), file)),
            );
            for (house, file) in houses {
                if targets.iter().any(|guid| autoit_int(guid) == house) {
                    let max = max_of(file);
                    found.0[kind] = Some(found.0[kind].map_or(max, |old| old.min(max)));
                }
            }
        }
        found
    }

    pub(crate) fn count(&self) -> usize {
        self.0.iter().flatten().count()
    }

    /// `$MINMAXSTORAGE`, shown in `$IBASE`; 999 without residents.
    pub(crate) fn base(&self) -> i64 {
        self.0.iter().flatten().copied().fold(999, i64::min)
    }

    /// Several kinds only work together from the farmers (10) upwards and
    /// without scholars.
    pub(crate) fn valid(&self) -> bool {
        if self.base() == 10 {
            self.0[SCHOLAR].is_none()
        } else {
            self.count() == 1
        }
    }

    /// How many goods the residents of `kind` need.
    pub(crate) fn goods(&self, kind: usize) -> i64 {
        self.0[kind].unwrap_or(0) / self.base().max(1)
    }
}

/// The goods offered to one kind after the other, from the lowest up.
#[derive(Debug, Default)]
pub(crate) struct Offer {
    /// `$ODICTTRACKER`: chosen goods.
    chosen: Vec<String>,
    /// `$ODICTLOWER`: needs of the kinds before.
    seen: Vec<String>,
}

impl Offer {
    /// The needs that are new for this kind, and how many of them to choose:
    /// goods chosen before that it needs as well count for it.
    pub(crate) fn next(&mut self, needs: &[String], goods: i64) -> (Vec<String>, usize) {
        let known = needs.iter().filter(|need| self.chosen.contains(need));
        let missing = goods - known.count() as i64;
        let mut new = Vec::new();
        for need in needs {
            if !self.seen.contains(need) {
                self.seen.push(need.clone());
                if !self.chosen.contains(need) {
                    new.push(need.clone());
                }
            }
        }
        (new, missing.max(0) as usize)
    }

    pub(crate) fn choose(&mut self, guid: &str) {
        self.chosen.push(guid.to_owned());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guids(list: &[&str]) -> Vec<String> {
        list.iter().map(|guid| (*guid).to_owned()).collect()
    }

    #[test]
    fn valid_combinations() {
        let max = |file: &str| match autoit_int(file) {
            1_010_343 => 10,
            1_010_344 => 20,
            1_010_345 => 30,
            _ => 0,
        };
        let none = Residents::of(&[], max);
        assert_eq!((none.count(), none.base(), none.valid()), (0, 999, false));
        // Farmers and workers, the workers listed twice.
        let two = Residents::of(&guids(&["1010344", "1010343", "1010344"]), max);
        assert_eq!((two.count(), two.base(), two.valid()), (2, 10, true));
        assert_eq!((two.goods(0), two.goods(1)), (1, 2));
        // Workers alone, but not workers and artisans.
        assert!(Residents::of(&guids(&["1010344"]), max).valid());
        assert!(!Residents::of(&guids(&["1010344", "1010345"]), max).valid());
    }

    #[test]
    fn extra_houses_count_for_their_kind_with_the_smallest_limit() {
        let max = |file: &str| match autoit_int(file) {
            1_010_347 => 50,
            406 => 2500,
            601_882 => 75,
            601_883 => 100,
            601_888 => 60,
            6086 => 30,
            5405 => 40,
            _ => 0,
        };
        let investor = Residents::of(&guids(&["601883"]), max);
        assert_eq!(
            (investor.count(), investor.base(), investor.valid()),
            (1, 100, true)
        );
        let both = Residents::of(&guids(&["601882", "406", "601883"]), max);
        assert_eq!((both.count(), both.base(), both.valid()), (1, 75, true));
        let mixed = Residents::of(&guids(&["601888", "601882"]), max);
        assert_eq!((mixed.count(), mixed.base(), mixed.valid()), (2, 60, false));
        let artistas = Residents::of(&guids(&["5405", "6086"]), max);
        assert_eq!(
            (artistas.count(), artistas.base(), artistas.valid()),
            (1, 30, true)
        );
    }

    #[test]
    fn goods_of_lower_residents_count_for_higher_ones() {
        let mut offer = Offer::default();
        assert_eq!(
            offer.next(&guids(&["fish", "schnapps"]), 1),
            (guids(&["fish", "schnapps"]), 1)
        );
        offer.choose("fish");
        // One of two goods is chosen already; schnapps is not offered again.
        assert_eq!(
            offer.next(&guids(&["fish", "schnapps", "bread", "beer"]), 2),
            (guids(&["bread", "beer"]), 1)
        );
        assert_eq!(offer.next(&guids(&["fish"]), 1), (vec![], 0));
    }
}
