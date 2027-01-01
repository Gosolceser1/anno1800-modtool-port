//! How Anno 117 shakes the picture: its CameraShakeConfig assets, that of a rock that hits the ground and that of an
//! earthquake. Anno 1800 has none (no such tag in any of its config files).
//!
//! Which two are taken is read from what uses them: a projectile names the shake of its impact, an action of the
//! tremor's quest starts the other. OscillationSpeed counts cells of the noise in a millisecond (0x1435373dc).
//! The strength is 0x143537630, the turn 0x143537453 (ANNO117-VOLCANO-PHASES.md).
use crate::noise_117::{Curve, Noise};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shake {
    /// Seconds.
    pub lasts: f64,
    /// How far the camera goes at most, in metres.
    pub high: f64,
    /// So many cells of the noise a second.
    pub cells: f64,
    /// How far the camera turns at most, in degrees, and its own cells of the noise a second.
    pub turns: f64,
    pub turn_cells: f64,
    /// It comes with this curve until that share of its time, and goes with the other from that share on.
    comes: (Curve, f64),
    goes: (Curve, f64),
    /// From so far away on nothing of it is felt, less and less until there. None: felt everywhere.
    until: Option<(Curve, f64)>,
}

impl Shake {
    /// How much of it there is after so many *seconds* for a camera *far* from where it began, 0 to 1.
    pub fn strength(&self, noise: &Noise, seconds: f64, far: f64) -> f64 {
        let share = seconds / self.lasts;
        if share >= 1.0 {
            return 0.0;
        }
        let share = share.max(0.0);
        let ((comes, end), (goes, start)) = (self.comes, self.goes);
        let comes = if end > share { noise.bent(comes, share / end) } else { 1.0 };
        let goes = if share <= start {
            1.0
        } else {
            noise.bent(goes, 1.0 - (share - start) / (1.0 - start))
        };
        comes * goes * self.felt(noise, far)
    }

    /// What of it is felt so *far* from where it began.
    pub fn felt(&self, noise: &Noise, far: f64) -> f64 {
        self.until
            .map_or(1.0, |(curve, most)| noise.bent(curve, ((most - far) / most).clamp(0.0, 1.0)))
    }
}

/// `None`: NOT FOUND.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shakes {
    pub hit: Option<Shake>,
    pub tremor: Option<Shake>,
    pub noise: Option<Noise>,
}

const CONFIG: &str = "<CameraShakeConfig>";

/// Where *what* stands first. It looks at the last letter and goes on by as many as that one allows (Horspool): the
/// assets are 44 MB long.
fn find(text: &[u8], what: &[u8]) -> Option<usize> {
    let last = what.len().checked_sub(1)?;
    let mut steps = [what.len(); 256];
    for (at, &letter) in what[..last].iter().enumerate() {
        steps[usize::from(letter)] = last - at;
    }
    let mut at = 0;
    while let Some(&letter) = text.get(at + last) {
        if letter == what[last] && text[at..].starts_with(what) {
            return Some(at);
        }
        at += steps[usize::from(letter)];
    }
    None
}

/// What stands between the first *from* and the next *to*, and what follows.
fn between<'a>(text: &'a [u8], from: &str, to: &str) -> Option<(&'a [u8], &'a [u8])> {
    let text = &text[find(text, from.as_bytes())? + from.len()..];
    let end = find(text, to.as_bytes())?;
    Some((&text[..end], &text[end + to.len()..]))
}

/// The number that most of the tags *tag* have; of several the first one. With *inner* it stands in that tag, which
/// comes at once.
fn most_used(assets: &[u8], tag: &str, inner: &str) -> Option<u64> {
    let mut counts: Vec<(u64, usize)> = Vec::new();
    let mut rest = assets;
    while let Some(at) = find(rest, tag.as_bytes()) {
        rest = &rest[at + tag.len()..];
        let Some(own) = rest.trim_ascii_start().strip_prefix(inner.as_bytes()) else { continue };
        let digits = own.iter().take_while(|letter| letter.is_ascii_digit()).count();
        let number = std::str::from_utf8(&own[..digits]).ok().and_then(|own| own.parse().ok());
        let Some(number) = number.filter(|_| own.get(digits) == Some(&b'<')) else { continue };
        match counts.iter_mut().find(|own| own.0 == number) {
            Some(own) => own.1 += 1,
            None => counts.push((number, 1)),
        }
    }
    let most = counts.iter().map(|own| own.1).max()?;
    counts.iter().find(|own| own.1 == most).map(|own| own.0)
}

fn number(text: &[u8], tag: &str) -> Option<f64> {
    let own = between(text, &format!("<{tag}>"), "<")?.0;
    std::str::from_utf8(own).ok()?.trim().parse().ok()
}

fn lasts(config: &[u8]) -> Option<f64> {
    number(config, "Duration")
}

/// What the asset says in the tag *part*, or else what is usual.
struct Said<'a>(&'a [u8], Option<&'a [u8]>);

impl Said<'_> {
    fn first<T>(&self, part: &str, read: impl Fn(&[u8]) -> Option<T>) -> Option<T> {
        let of = |own| read(between(own, &format!("<{part}>"), &format!("</{part}>"))?.0);
        of(self.0).or_else(|| of(self.1?))
    }

    fn number(&self, part: &str, tag: &str) -> Option<f64> {
        self.first(part, |own| number(own, tag))
    }

    fn curve(&self, part: &str, tag: &str) -> Option<Curve> {
        let name =
            self.first(part, |own| Some(between(own, &format!("<{tag}>"), "<")?.0.to_vec()))?;
        Curve::named(std::str::from_utf8(&name).ok()?.trim())
    }
}

fn shake(assets: &[u8], guid: u64, usual: Option<&[u8]>) -> Option<Shake> {
    let asset = between(assets, &format!("<GUID>{guid}</GUID>"), "</Asset>")?.0;
    let own = between(asset, CONFIG, "</CameraShakeConfig>")?.0;
    let lasts = lasts(own).or_else(|| lasts(usual?))?;
    let said = Said(own, usual);
    let (moves, eases, begins) = ("TranslationConfig", "EasingConfig", "OriginDistanceConfig");
    let turns = "RotationConfig";
    let cells = said.number(moves, "OscillationSpeed")?;
    let until = said.number(begins, "MaxOriginDistance").filter(|own| *own > 0.0);
    let until = match until {
        Some(most) => Some((said.curve(begins, "OriginEasingType")?, most)),
        None => None,
    };
    (lasts > 0.0 && cells > 0.0).then_some(Shake {
        lasts: lasts / 1000.0,
        high: said.number(moves, "MaxIntensity")?,
        cells: cells * 1000.0,
        turns: said.number(turns, "MaxIntensity")?,
        turn_cells: said.number(turns, "OscillationSpeed")? * 1000.0,
        comes: (said.curve(eases, "EasingTypeIn")?, said.number(eases, "EasingInEnd")?),
        goes: (said.curve(eases, "EasingTypeOut")?, said.number(eases, "EasingOutStart")?),
        until,
    })
}

/// *properties*: properties.xml, which has what an asset does not say itself. *noise*: `Noise::read`.
pub fn read(assets: &[u8], properties: &[u8], noise: Option<Noise>) -> Shakes {
    let mut rest = properties;
    let usual = std::iter::from_fn(|| {
        let (own, after) = between(rest, CONFIG, "</CameraShakeConfig>")?;
        rest = after;
        Some(own)
    })
    .find(|own| lasts(own).is_some());
    let of = |tag, inner| shake(assets, most_used(assets, tag, inner)?, usual);
    Shakes {
        hit: of("<CameraShakeImpact>", ""),
        tremor: of("<ActionStartCameraShake>", CONFIG),
        noise,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_found_where_it_stands_first() {
        let text = b"<a<ab><abc><abc>";
        for what in ["<abc>", "<", "<ab>", ">", "<abc><abc>", "<abd>", "abc"] {
            assert_eq!(
                find(text, what.as_bytes()),
                std::str::from_utf8(text).unwrap().find(what),
                "{what}"
            );
        }
    }

    #[test]
    fn the_most_used_shake_is_taken_and_what_it_lacks_is_usual() {
        let assets = b"<CameraShakeImpact>7</CameraShakeImpact><CameraShakeImpact>8</CameraShakeImpact>\
            <CameraShakeImpact>8</CameraShakeImpact>\
            <ActionStartCameraShake>\n <CameraShakeConfig>9</CameraShakeConfig>\
            <Asset><GUID>8</GUID><CameraShakeConfig><Duration>500</Duration></CameraShakeConfig></Asset>\
            <Asset><GUID>9</GUID></Asset><Asset><CameraShakeConfig><Duration>1</Duration></CameraShakeConfig></Asset>";
        let usual = b"<CameraShakeConfig>1</CameraShakeConfig><CameraShakeConfig><Duration>9</Duration>\
            <TranslationConfig><MaxIntensity>0.5</MaxIntensity><OscillationSpeed>0.02</OscillationSpeed>\
            </TranslationConfig><RotationConfig><MaxIntensity>0.3</MaxIntensity>\
            <OscillationSpeed>0.01</OscillationSpeed></RotationConfig><EasingConfig><EasingTypeIn>EaseInExpo</EasingTypeIn><EasingTypeOut>Linear\
            </EasingTypeOut><EasingInEnd>0</EasingInEnd><EasingOutStart>0.5</EasingOutStart></EasingConfig>\
            </CameraShakeConfig>";
        let found = read(assets, usual, None);
        let hit = found.hit.expect("the shake 8");
        assert_eq!(
            (hit.lasts, hit.high, hit.cells, hit.until, found.tremor),
            (0.5, 0.5, 20.0, None, None)
        );
        assert_eq!((hit.turns, hit.turn_cells), (0.3, 10.0));
        let noise = crate::noise_117::tests::noise();
        let of = |seconds| hit.strength(&noise, seconds, 1e9);
        assert_eq!([of(0.0), of(0.25), of(0.375), of(0.5)], [1.0, 1.0, 0.5, 0.0]);
        assert_eq!(read(assets, b"", None), Shakes::default());
    }
}
