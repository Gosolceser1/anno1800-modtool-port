//! Who of the people, animals and carts at a building stays at home at night.
//!
//! The twin of app/night_people.py. 0x140ed4fb0 of Anno 1800, 0x143c2a420 with 0x142cfc6f0 of Anno 117, for each game on
//! its own with the same result: the building says who hides (everybody, some by lot, nobody), unless the asset of the
//! actor says it itself. An actor of the .fc that is always visible is never asked.
//!
//! Not in it: a volcano or a threat that hides people, and quests that overrule a building (Anno 117).
use super::assets::Assets;
use super::numbers::NightNumbers;

/// When somebody is out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Night {
    /// While the share of the day (0 to 1) is above this,
    pub above: f64,
    /// or while it is not.
    pub is_inverted: bool,
    /// How long they take to come or go.
    pub seconds: f64,
}

impl Night {
    pub fn is_out(&self, day: f64) -> bool {
        (day > self.above) != self.is_inverted
    }
}

impl Assets {
    /// None: somebody with the asset *unit* is always out. *owner*: the asset of the building, if one names it. *lot*:
    /// any number, which stands for the address that the games take.
    pub fn night(
        &self,
        owner: Option<i64>,
        unit: i64,
        lot: u32,
        numbers: &NightNumbers,
    ) -> Option<Night> {
        let least = self.least_at_night?;
        let share = f64::from(lot % numbers.parts) / f64::from(numbers.parts);
        let night =
            |above, is_inverted| Some(Night { above, is_inverted, seconds: numbers.seconds });
        // The exes test the numbers of these names, in the order of their tables: 0x1452d1df8 of Anno 1800,
        // 0x1456530f0 of Anno 117.
        match self.own_night(unit) {
            "" | "Default" => {}
            own @ ("OnlyShowAtNight" | "OnlyShowAtDay") => {
                return night(share / 2.0, own == "OnlyShowAtNight");
            }
            _ => return None,
        }
        match self.building_night(owner) {
            "HideAll" => night(share / 2.0, false),
            "HideRand" if share >= least => night((share - least) / (1.0 - least), false),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn some_are_out_at_night() {
        let own = Night { above: 0.25, is_inverted: false, seconds: 1.0 };
        assert!(own.is_out(0.5) && !own.is_out(0.25));
        assert!(!Night { is_inverted: true, ..own }.is_out(0.5));
    }
}
