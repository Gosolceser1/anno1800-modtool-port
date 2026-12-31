//! The workforce of a building follows its region (`CONVERTGUID`, 57732).

use modtool_features::guid::workforce_for_region;

/// Number and amount of an upkeep.
type Upkeep = (String, String);

/// A building of several regions has no workforce. The original forgets it then, so that it is lost
/// when the new region is ticked before the old one is cleared, but converted the other way round.
/// Here it comes back as soon as one region is left.
#[derive(Debug, Clone, Default)]
pub(super) struct RegionWorkforce([Option<Upkeep>; 2]);

impl RegionWorkforce {
    /// The upkeep `current` of a slot in `region`, and the participant this region belongs to.
    pub(super) fn convert(
        &mut self,
        slot: usize,
        current: Upkeep,
        region: &str,
    ) -> (Upkeep, Option<usize>) {
        let several = region.contains(';');
        let current = if several || !current.0.is_empty() {
            current
        } else {
            self.0[slot].take().unwrap_or(current)
        };
        let (guid, participant) = workforce_for_region(&current.0, region);
        if guid.is_empty() && !current.0.is_empty() {
            self.0[slot] = Some(current);
            return (Upkeep::default(), participant);
        }
        if !several {
            self.0[slot] = None;
        }
        let amount = if guid.is_empty() {
            String::new()
        } else {
            current.1
        };
        ((guid, amount), participant)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_order_of_the_clicks_does_not_matter() {
        let mut parked = RegionWorkforce::default();
        let mut convert = |guid: &str, amount: &str, region| {
            let current = (guid.to_owned(), amount.to_owned());
            let ((guid, amount), _) = parked.convert(1, current, region);
            format!("{guid} {amount}")
        };
        assert_eq!(convert("1010115", "25", "Moderate;Africa"), " ");
        assert_eq!(convert("", "", "Moderate;Arctic;Africa"), " ");
        assert_eq!(convert("", "", "Africa"), "114340 25");
        // Back to where it was, without a detour through another region
        assert_eq!(convert("1010115", "25", "Moderate;Africa"), " ");
        assert_eq!(convert("", "", "Moderate"), "1010115 25");
        assert_eq!(convert("", "", "Moderate"), " ", "removed by hand");
        // Another upkeep was chosen meanwhile.
        assert_eq!(convert("1010115", "25", "Moderate;Africa"), " ");
        assert_eq!(convert("1010017", "9", "Moderate"), "1010017 9");
        assert_eq!(convert("", "", "Moderate"), " ");
    }
}
