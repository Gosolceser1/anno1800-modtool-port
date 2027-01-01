//! Which piece of an island shows what the ground of its region is like. That is this program's choice, no rule of the
//! games: the square of dry land whose materials are the commonest on the dry land of the islands of the region. So it is
//! grass where grass grows, and no marsh, beach, cliff or bed of a river, though those are flatter.
//!
//! Of each metre the material that one sees is taken: the topmost one that covers at least half of it, else that with
//! the largest share. Its weight is on how many metres it is seen, by the greatest weight there is; steep metres are not
//! counted, for nobody builds there. How good a square is, is the geometric mean of the weights of its metres: so two
//! kinds of grass are both good, and a little rare rock is bad. A steep metre has the least weight.
use std::collections::{BTreeMap, HashMap};

use crate::filedb::{self, Entry};
use crate::land::{FIVE, SLOTS, metres, number, words};

/// So much of a metre covers what is below it.
const COVERS: f64 = 0.5;
/// The least weight.
const LEAST: f64 = 0.001;
/// A metre is steep when its ground rises by more than this over a metre, in steps of the coarse height map (a quarter
/// of a metre, if a step is 1/256 m as our notes say).
const STEEP: i32 = 64;

/// The material that one sees on each metre of an island, by its picture; None: no dry land.
pub(crate) struct Seen {
    side: usize,
    all: Vec<Option<u8>>,
    steep: Vec<bool>,
    names: BTreeMap<u8, String>,
}

/// How often each material is seen on some islands.
#[derive(Default)]
pub(crate) struct Common(HashMap<String, f64>);

impl Common {
    pub fn adds(&mut self, own: &Seen) {
        for name in own.flat().filter_map(|one| own.names.get(&one)) {
            match self.0.get_mut(name) {
                Some(many) => *many += 1.0,
                None => drop(self.0.insert(name.clone(), 1.0)),
            }
        }
    }
}

/// Sums over all that lies before a place in both directions, for those of any square.
struct Sums {
    side: usize,
    all: Vec<f64>,
}

impl Sums {
    fn new(side: usize, of: impl Fn(usize) -> f64) -> Self {
        let mut all = vec![0.0; (side + 1) * (side + 1)];
        for z in 0..side {
            let mut row = 0.0;
            for x in 0..side {
                row += of(z * side + x);
                all[(z + 1) * (side + 1) + x + 1] = all[z * (side + 1) + x + 1] + row;
            }
        }
        Self { side: side + 1, all }
    }

    fn of(&self, [x, z]: [usize; 2], wide: usize) -> f64 {
        let at = |x: usize, z: usize| self.all[z * self.side + x];
        at(x + wide, z + wide) - at(x, z + wide) - at(x + wide, z) + at(x, z)
    }
}

impl Seen {
    fn flat(&self) -> impl Iterator<Item = u8> {
        self.all.iter().zip(&self.steep).filter(|own| !own.1).filter_map(|own| *own.0)
    }

    /// The best square of *wide* metres: where it begins, and how good it is, 0 to 1. None: no dry land is so wide.
    pub fn best(&self, common: &Common, wide: f64) -> Option<([usize; 2], f64)> {
        let mut many = [0.0_f64; 256];
        for (own, name) in &self.names {
            many[usize::from(*own)] = common.0.get(name).copied().unwrap_or(0.0);
        }
        best((&self.all, &self.steep), self.side, wide.ceil() as usize, &many)
    }
}

/// *seen*: the material of each metre, *steep*: whether it is, and how *many* metres each material has.
fn best((seen, steep): (&[Option<u8>], &[bool]), side: usize, wide: usize, many: &[f64; 256]) -> Option<([usize; 2], f64)> {
    let most = many.iter().copied().fold(1.0, f64::max);
    let weight = |at: usize| match seen[at] {
        Some(own) if !steep[at] => (many[usize::from(own)] / most).max(LEAST),
        _ => LEAST,
    };
    let good = Sums::new(side, |at| weight(at).ln());
    let wet = Sums::new(side, |at| if seen[at].is_none() { 1.0 } else { 0.0 });
    let last = side.checked_sub(wide)?;
    let mut found: Option<([usize; 2], f64, usize)> = None;
    for at in (0..=last).flat_map(|z| (0..=last).map(move |x| [x, z])) {
        if wet.of(at, wide) > 0.5 {
            continue;
        }
        let (own, off) = ((good.of(at, wide) / (wide * wide) as f64).exp(), at.map(|own| (2 * own).abs_diff(last)));
        let off = off[0] + off[1];
        // Of equal ones the one nearest to the middle of the island.
        if found.is_none_or(|found| own > found.1 + 1e-9 || (own > found.1 - 1e-9 && off < found.2)) {
            found = Some((at, own, off));
        }
    }
    found.map(|own| (own.0, own.1))
}

/// What one sees on the ground *own* of an island. *order*: the materials from the lowest to the topmost, with their
/// pictures. Err: what was NOT FOUND.
pub(crate) fn seen(own: &[Entry], order: &[(u8, String)]) -> Result<Seen, String> {
    let map = filedb::child(own, "CoarseHeightMap").ok_or("CoarseHeightMap")?;
    let high = number(map, "width").filter(|own| number(map, "height") == Some(*own)).ok_or("a square height map")?;
    let heights = filedb::bytes(map, "map").filter(|own| own.len() == high * high * 2).ok_or("its heights")?;
    let size = metres(own).ok_or("GridWidth")?.0;
    let side = size as usize;
    // As they lie in the file: Anno 117 has a coarse map there, and that is enough.
    let read = |name: &str| {
        let own = words(filedb::bytes(own, name).ok_or_else(|| name.to_owned())?);
        let side = own.len().isqrt();
        (side > 0 && side * side == own.len()).then_some((own, side)).ok_or_else(|| format!("a square {name}"))
    };
    let ((numbers, coarse), (shares, fine)) = (read("MaterialIDs2")?, read("MaterialAlphas2")?);
    let height = |x: usize, z: usize| {
        let own = &heights[(z * high + x) * 2..][..2];
        i32::from(i16::from_le_bytes([own[0], own[1]]))
    };
    let place = |at: usize| [at % side, at / side].map(|own| (own as f64 + 0.5) / side as f64);
    let on_heights = |at: usize| place(at).map(|own| (own * (high - 1) as f64).round() as usize);
    let steps = ((high - 1) / side).max(1);
    let is_steep = |at: usize| {
        let [x, z] = on_heights(at).map(|own| own.min(high - 1 - steps));
        let own = height(x, z);
        (height(x + steps, z) - own).abs().max((height(x, z + steps) - own).abs()) > STEEP
    };
    let see = |at: usize| {
        let on = |many: usize| place(at).map(|own| (own * many as f64) as usize);
        let [x, z] = on_heights(at);
        if height(x, z) <= 0 {
            return None;
        }
        let at = |many: usize| on(many)[1] * many + on(many)[0];
        let (numbers, shares) = (numbers[at(coarse)], shares[at(fine)]);
        let share = |material: u8| {
            let slots = (0..SLOTS).filter(|slot| numbers >> (5 * slot) & FIVE == u32::from(material));
            slots.map(|slot| f64::from(shares >> (5 * slot) & FIVE) / f64::from(FIVE)).sum::<f64>()
        };
        let covers = order.iter().rev().find(|own| share(own.0) >= COVERS);
        covers.or_else(|| order.iter().max_by(|a, b| share(a.0).total_cmp(&share(b.0)))).map(|own| own.0)
    };
    let all = 0..side * side;
    let (all, steep) = (all.clone().map(see).collect(), all.map(is_steep).collect());
    Ok(Seen { side, all, steep, names: order.iter().cloned().collect() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_commonest_ground_is_taken_and_no_sea() {
        let side = 40;
        let of = |at: usize| match (at % side, at / side) {
            (x, _) if x < 8 => None,
            (_, z) if z < 12 => Some(3), // a marsh
            (x, _) if x > 32 => Some(2), // a cliff
            _ => Some(1),
        };
        let seen: Vec<_> = (0..side * side).map(of).collect();
        let mut many = [0.0; 256];
        (many[1], many[2], many[3]) = (600.0, 200.0, 300.0);
        let mut steep = vec![false; side * side];
        let best = |steep: &[bool], wide| best((&seen, steep), side, wide, &many);
        assert_eq!(best(&steep, 8), Some(([16, 16], 1.0)));
        // Not on a slope there.
        steep[20 * side + 20] = true;
        let (at, good) = best(&steep, 8).unwrap();
        assert!(good == 1.0 && at != [16, 16]);
        let (at, good) = best(&steep, 28).unwrap();
        assert!(at[0] >= 8 && good < 1.0);
        assert_eq!(best(&steep, 36), None);
        assert_eq!(best(&steep, 44), None);
    }
}
