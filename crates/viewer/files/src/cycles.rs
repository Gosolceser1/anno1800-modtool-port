//! A picture that changes over time (model_frame_cycle.fx). No light falls on it.
//!
//! Anno 1800 has the pictures side by side; the next one comes in during the last seconds of the one before it. Anno 117
//! has them in rows (functions_flipbook.fxh), and each one passes into the next all the time.
use crate::game::Which;
use crate::layers::{Film, Shipped};
use crate::templates::Fields;

#[derive(Clone, Debug, PartialEq)]
pub struct Cycle {
    pub film: Film,
    /// By how many of its widths and heights it moves in a second.
    pub scroll: [f64; 2],
    pub change: Change,
    /// What is less opaque is left out.
    pub limit: f64,
    /// Anno 117: the alpha of the picture says how much of it is seen.
    pub is_mixed: bool,
    /// Anno 117: the red of the picture is a place in this one, which has the colours.
    pub colors: Option<String>,
    /// The same for what shines, with its strength.
    pub glow: Option<(String, f64)>,
}

/// How one picture gives way to the next.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    /// Anno 1800: in the last part of its time. The *way* is FRAME_BLEND_MODE: 0 the next one grows, 1 it rolls in from
    /// the left, 2 from a corner, 3 it fades in.
    AtTheEnd { part: f64, way: u8 },
    /// Anno 117.
    Always,
}

impl Cycle {
    /// None: a number of it is missing, or there is no picture to show.
    pub(crate) fn of(
        fields: &Fields,
        which: Which,
        limit: Option<f64>,
        shipped: Shipped,
    ) -> Option<Self> {
        let number = |name: &str| fields.number(name);
        let two = |name: &str| Some([number(&format!("{name}.x"))?, number(&format!("{name}.y"))?]);
        let scroll = two("ctexscrollspeed")?;
        let own = match which {
            Which::Anno1800 => {
                let (frames, seconds) = (number("cnumframes")?, number("cframeduration")?);
                let film = Film {
                    columns: frames,
                    rows: 1.0,
                    frames,
                    frame_duration: seconds,
                    tiling: [1.0; 2],
                };
                let way = fields.value("frame_blend_mode").parse().ok()?;
                let change = Change::AtTheEnd { part: number("cblendduration")? / seconds, way };
                let limit = number("calpharef")?;
                Self { film, scroll, change, limit, is_mixed: false, colors: None, glow: None }
            }
            Which::Anno117 => {
                let tiling = two("ctextiling")?;
                let film = if fields.is_on("flipbook_enabled") {
                    Film {
                        columns: number("cnumsubimagesx")?,
                        rows: number("cnumsubimagesy")?,
                        frames: number("cnumframes")?,
                        frame_duration: number("cframeduration")?,
                        tiling,
                    }
                } else {
                    Film { columns: 1.0, rows: 1.0, frames: 1.0, frame_duration: 1.0, tiling }
                };
                let mut ramp = |switch, name| fields.is_on(switch).then(|| shipped(name)).flatten();
                Self {
                    film,
                    scroll,
                    change: Change::Always,
                    limit: limit?,
                    is_mixed: fields.is_on("calphablendenabled"),
                    colors: ramp("cenablediffuseramp", "cdiffuseramptex"),
                    glow: ramp("cenableemissiveramp", "cemissiveramptex")
                        .zip(number("cemissiveintensity")),
                }
            }
        };
        let is_film = own.film.columns >= 1.0 && own.film.rows >= 1.0 && own.film.frames >= 1.0;
        (is_film && own.film.frame_duration > 0.0).then_some(own)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cfg::Node;
    use crate::templates::Asked;

    fn read(which: Which, all: &[(&str, &str)]) -> Option<Cycle> {
        let field = |&(name, text): &(&str, &str)| Node {
            name: name.into(),
            text: text.into(),
            ..Node::default()
        };
        let node = Node { children: all.iter().map(field).collect(), ..Node::default() };
        let fields = Fields { node: &node, templates: Vec::new(), asked: Asked::All };
        Cycle::of(&fields, which, Some(0.5), &mut |name| Some(name.into()))
    }

    #[test]
    fn anno_1800_has_its_pictures_side_by_side() {
        // The easel of the painter.
        let mut all = vec![
            ("cnumframes", "8"),
            ("cframeduration", "10"),
            ("frame_blend_mode", "3"),
            ("cblendduration", "2"),
            ("calpharef", "0"),
            ("ctexscrollspeed.x", "0"),
            ("ctexscrollspeed.y", "0"),
        ];
        let own = read(Which::Anno1800, &all).unwrap();
        assert_eq!((own.film.columns, own.film.rows, own.film.frames), (8.0, 1.0, 8.0));
        assert_eq!((own.change, own.limit), (Change::AtTheEnd { part: 0.2, way: 3 }, 0.0));
        all[1].1 = "0";
        assert_eq!(read(Which::Anno1800, &all), None);
    }

    #[test]
    fn anno_117_has_them_in_rows_and_colours_them() {
        // The glow worms.
        let mut all = vec![
            ("flipbook_enabled", "1"),
            ("cnumsubimagesx", "4"),
            ("cnumsubimagesy", "3"),
            ("cnumframes", "12"),
            ("cframeduration", "0.8"),
            ("cenablediffuseramp", "0"),
            ("cenableemissiveramp", "1"),
            ("cemissiveintensity", "10"),
            ("calphablendenabled", "0"),
            ("ctexscrollspeed.x", "0"),
            ("ctexscrollspeed.y", "0"),
            ("ctextiling.x", "5"),
            ("ctextiling.y", "1"),
        ];
        let own = read(Which::Anno117, &all).unwrap();
        assert_eq!((own.film.columns, own.film.rows, own.film.tiling), (4.0, 3.0, [5.0, 1.0]));
        assert_eq!((own.colors, own.glow), (None, Some(("cemissiveramptex".into(), 10.0))));
        assert_eq!((own.change, own.limit, own.is_mixed), (Change::Always, 0.5, false));
        all[0].1 = "0";
        assert_eq!(read(Which::Anno117, &all).unwrap().film.frames, 1.0);
    }
}
