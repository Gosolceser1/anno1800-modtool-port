//! "Choose boosters" of the Item editor (73059-73235): which residents the
//! item is for and which goods it may offer them.

use modtool_core::autoit::autoit_int;
use modtool_features::editors::RESIDENT_POPULATION_FILES;

/// Kinds of residents with a label and a checkbox (tourists have none).
pub(crate) const KINDS: usize = 13;
/// Place of each kind in the lists of populations and their houses.
pub(crate) const POPULATION_OF_KIND: [usize; KINDS] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13];
/// Index of the scholars, who have goods of their own.
const SCHOLAR: usize = 5;

/// `$RESFIELD`: residents per house of the kinds the target list contains.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Residents(pub [Option<i64>; KINDS]);

impl Residents {
    /// `targets` are the traced objects of the target list; a house that is
    /// listed twice counts once (the original counted it twice and called the
    /// selection invalid).
    pub(crate) fn of(targets: &[String], max_of: impl Fn(usize) -> i64) -> Self {
        let mut found = Self::default();
        for (kind, population) in POPULATION_OF_KIND.into_iter().enumerate() {
            let house = autoit_int(RESIDENT_POPULATION_FILES[population]);
            if targets.iter().any(|guid| autoit_int(guid) == house) {
                found.0[kind] = Some(max_of(population));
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
        let max = |kind| [10, 20, 30, 40, 50, 40, 10, 20, 10, 20, 10, 20][kind];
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
