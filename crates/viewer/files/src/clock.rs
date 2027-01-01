//! The clock of a game: its named times of day, the hour that the light is drawn for, and which part of the day it is.
//!
//! Decoded in each game on its own, with the same result. The hour for the light: Anno 1800 0x14f4654e0, an older build
//! of Anno117.exe 0x14f5108b0. The part of the day: Anno 1800 0x14f466d40 with the hours that 0x1421a0630 reads from
//! NightTimespans into +0x38 to +0x44 of the asset; Anno 117 0x14348c290 with those that 0x142b31630 reads into +0x50 to
//! +0x5c. An hour that the asset leaves out comes from the DefaultValues of properties.xml (Anno 1800 0x142037d10,
//! Anno 117 0x1429c7010): in both games the asset names the sunset only.
use crate::cfg::Node;

const HOURS: f64 = 24.0;
const NAMES: [&str; 4] = ["Dawn", "Day", "Dusk", "Night"];
/// The hours that the clock is mapped with, in the order of `Clock::map`. The first is what an asset is known by.
const MAP: [&str; 6] = [
    "gametimesunrisestart",
    "gametimesunriseend",
    "gametimesunsetstart",
    "gametimesunsetend",
    "rendertimesunrisestart",
    "renderertimesunsetstart",
];
/// Where the parts of the day begin, in the order of `Clock::spans`.
const SPANS: [&str; 4] = ["beginsunrise", "endsunrise", "beginsunset", "endsunset"];
/// The tag in assets.xml that only the asset of the clock has.
pub(crate) const TAG: &str = "<GametimeSunriseStart>";

#[derive(Clone, Debug, PartialEq)]
pub struct Clock {
    /// The times at which a player can hold the day, by name, with their hours.
    pub times: Vec<(&'static str, f64)>,
    map: [f64; 6],
    spans: [f64; 4],
    /// TimeInterpolationFactor, which only Anno 117 has: steps for each hour that the day glides.
    pub(crate) often: Option<f64>,
    /// Seconds that a whole day takes at the plain speed of the game: `DayCycleDuration`, in thousandths. Anno 1800
    /// moves the hour on by 24 / (duration / 100) in each step (0x14f466170), and a step is 100 of its thousandths
    /// (0x14072470a). Anno 117 does the same on its own: 0x14f600290, and a step of 100 thousandths at 0x142fb59c3
    /// (confirmed 2026-12-28). None: NOT FOUND.
    pub day: Option<f64>,
}

/// Which part of the day it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Period {
    pub part: Part,
    /// How much of this part is over: 0 at its beginning, 1 at its end.
    pub progress: f64,
    /// How far the day has come for the people and the sounds: 0 all night, 1 all day, and in between from the
    /// start of the sunrise or the sunset to its end.
    pub daylight: f64,
}

/// In the order in which both games count them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Sunrise,
    Day,
    Sunset,
    Night,
}

impl Period {
    /// The day or the night, where no hour is known. By day it is what Anno 117 takes without the asset of its clock
    /// (0x14348c2bf to 0x14348c2d8); Anno 1800 starts with the same.
    pub fn plain(is_night: bool) -> Self {
        let (part, daylight) = if is_night { (Part::Night, 0.0) } else { (Part::Day, 1.0) };
        Self { part, progress: 0.5, daylight }
    }
}

impl Clock {
    /// Read the text of its asset, and what properties.xml says of all that it leaves out. None: one of its hours is
    /// missing.
    ///
    /// Night ships without a Time in both games. The reader first asks what the asset is made from (its base, the
    /// property in properties.xml), which names none either; then the value of the program counts, and that is 0,
    /// midnight: Anno1800.exe 0x1421a0064, Anno117.exe 0x142b315e0 (its value at 0x1474c7210 is never written).
    pub(crate) fn read(asset: &str, properties: &str) -> Option<Self> {
        let node = Node::read(asset);
        let usual = usual(properties);
        let hours = MAP.map(|name| node.find(name).and_then(|one| one.text.parse().ok()));
        let span = |name| {
            let own = [Some(&node), usual.as_ref()].into_iter().flatten();
            own.filter_map(|one| one.find("nighttimespans")?.number(name)).next()
        };
        let [Some(rise), Some(risen), Some(set), Some(gone)] = SPANS.map(span) else { return None };
        let hour = |name: &'static str| {
            let own = node.find(&name.to_lowercase())?;
            Some((name, own.number("time").unwrap_or(0.0)))
        };
        if hours.contains(&None) {
            return None;
        }
        Some(Self {
            times: NAMES.into_iter().filter_map(hour).collect(),
            map: hours.map(Option::unwrap_or_default),
            spans: [rise, risen, set, gone],
            often: node.find("timeinterpolationfactor").and_then(|one| one.text.parse().ok()),
            day: day(&node),
        })
    }

    /// The part of the day (0 midnight, 0.5 noon) that the light is drawn for at an hour of the clock. Sunrise and
    /// sunset keep their length and move to the hours that the map gives; the rest is stretched between them.
    pub fn light(&self, hour: f64) -> f64 {
        let [rise, risen, set, gone, light_rise, light_set] = self.map;
        let points = [
            (0.0, 0.0),
            (rise, light_rise),
            (risen, light_rise + risen - rise),
            (set, light_set),
            (gone, light_set + gone - set),
            (HOURS, HOURS),
        ];
        let hour = hour.rem_euclid(HOURS);
        for two in points.windows(2) {
            let ((start, light_start), (end, light_end)) = (two[0], two[1]);
            if hour <= end {
                let share = if end > start { (hour - start) / (end - start) } else { 0.0 };
                return (light_start + (light_end - light_start) * share).rem_euclid(HOURS) / HOURS;
            }
        }
        0.0
    }

    /// The part of the day at an hour of the clock. (Hours outside of the day, which no file has: Anno 1800 cuts them
    /// at 0 and 23.999, Anno 117 goes around.)
    pub fn period(&self, hour: f64) -> Period {
        let start = self.spans[0].rem_euclid(HOURS);
        let later = |own: f64| {
            own.rem_euclid(HOURS) + if own.rem_euclid(HOURS) < start { HOURS } else { 0.0 }
        };
        let [rise, risen, set, gone] = self.spans.map(later);
        let hour = later(hour);
        let (part, from, to) = if hour < risen {
            (Part::Sunrise, rise, risen)
        } else if hour < set {
            (Part::Day, risen, set)
        } else if hour < gone {
            (Part::Sunset, set, gone)
        } else {
            (Part::Night, gone, rise + HOURS)
        };
        let progress = if to > from { ((hour - from) / (to - from)).clamp(0.0, 1.0) } else { 0.0 };
        let daylight = match part {
            Part::Sunrise => progress,
            Part::Day => 1.0,
            Part::Sunset => 1.0 - progress,
            Part::Night => 0.0,
        };
        Period { part, progress, daylight }
    }
}

fn day(asset: &Node) -> Option<f64> {
    let own: f64 = asset.find("daycycleduration")?.text.trim().parse().ok()?;
    (own > 0.0).then_some(own / 1000.0)
}

/// What every asset of this kind says that says nothing else.
fn usual(properties: &str) -> Option<Node> {
    let mut parts = properties.split("<DayNightFeature>").skip(1);
    let own = parts.find_map(|part| {
        let own = part.split("</DayNightFeature>").next()?;
        own.contains("<NightTimespans>").then_some(own)
    });
    own.map(Node::read)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// For the tests of what goes by a clock.
    pub(crate) fn clock() -> Clock {
        Clock::read(&asset(""), USUAL).unwrap()
    }

    fn asset(without: &str) -> String {
        let hours: String = MAP
            .iter()
            .zip([6, 8, 18, 21, 6, 15])
            .filter(|(name, _)| **name != without)
            .map(|(name, hour)| format!("<{name}>{hour}</{name}>"))
            .collect();
        format!(
            "<FixTimes><Dawn><Time>6</Time></Dawn><Night><Icon>1</Icon></Night></FixTimes>{hours}{SUNSET}"
        )
    }

    /// As both games ship them.
    const SUNSET: &str = "<NightTimespans><BeginSunset>19.8</BeginSunset><EndSunset>22.8</EndSunset></NightTimespans>";
    const USUAL: &str = "<DefaultContainerValues><DayNightFeature><FixTimes /></DayNightFeature>\
        </DefaultContainerValues><DefaultValues><DayNightFeature><NightTimespans><BeginSunrise>2.4</BeginSunrise>\
        <EndSunrise>7.2</EndSunrise><BeginSunset>16.8</BeginSunset><EndSunset>21.6</EndSunset></NightTimespans>\
        </DayNightFeature></DefaultValues>";

    #[test]
    fn hours_of_the_clock_become_hours_of_the_light() {
        let clock = Clock::read(&asset(""), USUAL).unwrap();
        assert_eq!(clock.times, [("Dawn", 6.0), ("Night", 0.0)]);
        assert_eq!(clock.day, None);
        let says = "<A><DayCycleDuration>1500</DayCycleDuration></A>";
        assert_eq!(day(&Node::read(says)), Some(1.5));
        for (hour, light) in [
            (0.0, 0.0),
            (6.0, 6.0),
            (8.0, 8.0),
            (13.0, 11.5),
            (18.0, 15.0),
            (21.0, 18.0),
            (22.5, 21.0),
        ] {
            assert!((clock.light(hour) * HOURS - light).abs() < 1e-12, "{hour}");
        }
    }

    #[test]
    fn the_people_have_day_between_sunrise_and_sunset() {
        use Part::{Day, Night, Sunrise, Sunset};
        let clock = Clock::read(&asset(""), USUAL).unwrap();
        for (hour, part, progress, daylight) in [
            (0.6, Night, 0.5, 0.0), // from 22.8 to 26.4
            (2.4, Sunrise, 0.0, 0.0),
            (6.0, Sunrise, 0.75, 0.75),
            (13.5, Day, 0.5, 1.0),
            (19.8, Sunset, 0.0, 1.0),
            (21.3, Sunset, 0.5, 0.5),
            (22.8, Night, 0.0, 0.0),
            (24.6, Night, 0.5, 0.0),
        ] {
            let own = clock.period(hour);
            assert_eq!(own.part, part, "{hour}");
            assert!((own.progress - progress).abs() < 1e-9, "{hour}: {}", own.progress);
            assert!((own.daylight - daylight).abs() < 1e-9, "{hour}: {}", own.daylight);
        }
    }

    #[test]
    fn a_clock_without_one_of_its_hours_is_none() {
        assert!(MAP.iter().all(|name| Clock::read(&asset(name), USUAL).is_none()));
        assert!(Clock::read(&asset(""), "").is_none());
    }
}
