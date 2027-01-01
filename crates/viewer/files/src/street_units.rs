//! How large Anno 1800 draws those who go about on their own between the buildings, its
//! `TrafficFeedbackUnit`: carts, what these pull, woodcutters, people in the streets.
//!
//! `UnitScaleFactor` of the asset `FeedbackParametersGlobal` (0x142212c30 takes the tag). The exe
//! makes the size of the drawn object of it when it creates one (0x140c0546d, 0x140c0b394, read on
//! 2026-12-29), and the way from a cart to what it pulls gets smaller with it (0x140ee29eb). It
//! also makes their speed smaller when that comes from the .cfg (0x140c0663d; `SpeedSource`).
//! People of a building have their size in the .fc of that building and do not take it.
//!
//! Anno 117 has no such word, neither in its exe nor in its files: they are as large as they are.
use crate::game::Which;

const FROM: &[u8] = b"<UnitScaleFactor>";

/// *assets*: the text of assets.xml. None: Anno 1800 does not say it.
pub fn size(which: Which, assets: &[u8]) -> Option<f64> {
    if which == Which::Anno117 {
        return Some(1.0);
    }
    // It stands near the end.
    let at = assets.windows(FROM.len()).rposition(|own| own == FROM)? + FROM.len();
    let rest = &assets[at..];
    let end = rest.iter().position(|own| *own == b'<')?;
    let own = std::str::from_utf8(&rest[..end]).ok()?.trim().parse::<f64>().ok()?;
    Some(own).filter(|own| *own > 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_anno_1800_has_a_factor() {
        let text = b"<A><UnitScaleFactor>0.25</UnitScaleFactor></A>";
        assert_eq!(size(Which::Anno1800, text), Some(0.25));
        assert_eq!(size(Which::Anno1800, b"<A></A>"), None);
        assert_eq!(size(Which::Anno117, text), Some(1.0));
    }
}
