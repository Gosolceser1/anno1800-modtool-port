//! What the ground of an island does to a material: how its vertices follow the height, and the rocks of Anno 1800 that
//! wear the stone of the landscape.
//!
//! The twin of the materials in app/terrain_adapt.py and of `drawn` in app/terrain_stone_1800.py, which name the code of
//! the games. Not in it: what a rock takes from the place where it stands (cUseTerrainGrit, USE_TERRAIN_TINT,
//! cAdaptToTerrainNormal).
use crate::cfg::Node;
use crate::game::{Game, Which};
use crate::parts::Part;
use crate::templates::Fields;

/// How the vertices of a material follow the ground. None of the three: all of them go with the height of the ground
/// where the object stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Follow {
    /// Each vertex lies on the ground below it, `Shaders::ground_lift` above it.
    pub is_absolute: bool,
    /// The colour of a vertex says how much it follows (`weight`).
    pub is_weighted: bool,
    /// Anno 117: vertices with a pivot of their own follow whole.
    pub has_pivots: bool,
}

impl Follow {
    pub(crate) fn of(fields: &Fields) -> Option<Self> {
        let is_on = |name| fields.is_on(name);
        (is_on("adjust_to_terrain_height") || is_on("cadjusttoterrainheight")).then(|| Self {
            is_absolute: is_on("absolute_terrain_adaption"),
            is_weighted: is_on("vertex_colored_terrain_adaption"),
            has_pivots: is_on("vertex_colored_local_pivots"),
        })
    }

    /// How much a vertex with this colour follows: model_base.fxh:495 of Anno 1800, 616 to 680 of Anno 117.
    pub fn weight(&self, [red, green, blue, _]: [u8; 4], which: Which) -> f64 {
        let missing = |value: u8| 1.0 - f64::from(value) / 255.0;
        match which {
            _ if !self.is_weighted && !self.has_pivots => 1.0,
            Which::Anno1800 => missing(red),
            Which::Anno117 if self.has_pivots && green != 0 || !self.is_weighted => 1.0,
            Which::Anno117 => missing(blue),
        }
    }
}

/// How a part stands on the ground (app/terrain_adapt.py).
#[derive(Clone, Copy, Default)]
pub struct Stands {
    /// How far above the ground, for its materials that follow it.
    pub above: f64,
    /// It goes up and down with the ground.
    pub goes_along: bool,
    /// How far above the ground a vertex lies that has to be on it.
    pub lift: Option<f64>,
}

impl Stands {
    pub fn of(part: &Part, game: &Game) -> Self {
        Self {
            above: part.above_ground,
            goes_along: part.goes_with_ground,
            lift: game.shaders().ground_lift,
        }
    }

    /// How much lower that *follow* has a vertex of this color at the height *y* of a part that is
    /// placed at the height *stands*, and how much of the way it goes with the ground.
    pub fn lowers(
        &self,
        follow: Follow,
        color: [u8; 4],
        which: Which,
        y: f64,
        stands: f64,
    ) -> [f64; 2] {
        let weight = follow.weight(color, which);
        let drop = match self.lift {
            Some(lift) if follow.is_absolute => y - (stands - self.above) - lift,
            None if follow.is_absolute => 0.0, // told by `Shaders::not_found`
            _ => self.above,
        };
        [weight * drop, weight]
    }
}

/// The stone of the landscape on a rock.
#[derive(Clone, Debug, PartialEq)]
pub struct Stone {
    /// Metres of the picture, its colours and normals (ENABLE_TERRAIN_MATERIAL).
    pub rock: Option<(f64, String, String)>,
    /// Snow and ice (ENABLE_ARCTIC_SHADING).
    pub frost: Option<Frost>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Frost {
    pub tiling: f64,
    pub distortion: f64,
    pub depth: f64,
    /// The gloss picture, that of the landscape where the rock wears its stone.
    pub gloss: String,
    pub ice: String,
}

impl Stone {
    /// None: no rock, or something of it is not there; its name is then in *missing*.
    pub(crate) fn of(
        fields: &Fields,
        prop: &Node,
        find: impl Fn(&str) -> Option<String>,
        missing: &mut Vec<String>,
    ) -> Option<Self> {
        if !prop.value("type").eq_ignore_ascii_case("terrain") {
            return None;
        }
        let is_on = |name| matches!(fields.value(name).to_lowercase().as_str(), "1" | "true");
        let (has_rock, has_frost) =
            (is_on("enable_terrain_material"), is_on("enable_arctic_shading"));
        let mut need = |name: &str, found: Option<String>| {
            if found.is_none() {
                missing.push(format!("the stone of a rock: {name}"));
            }
            found
        };
        let mut picture = |name: &str| need(name, find(fields.value(name)));
        let rock = if has_rock {
            let size = fields.number("cterraintexrepetition").filter(|&size| size != 0.0)?;
            Some((size, picture("cpropterraindiffusetex")?, picture("cpropterrainnormaltex")?))
        } else {
            None
        };
        let gloss = if has_rock { "cpropterrainarcticspectex" } else { "cproparcticspectex" };
        let frost = if has_frost {
            Some(Frost {
                tiling: fields.number("csubsurfacetiling").filter(|&size| size != 0.0)?,
                distortion: fields.number("csubsurfacedistortion")?,
                depth: fields.number("csubsurfacedepth")?,
                gloss: picture(gloss)?,
                ice: picture("csubsurfacetex")?,
            })
        } else {
            None
        };
        (has_rock || has_frost).then_some(Self { rock, frost })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_colour_of_a_vertex_says_how_much_it_follows() {
        let own = Follow { is_weighted: true, ..Follow::default() };
        let color = [255, 9, 0, 0];
        assert_eq!(
            (own.weight(color, Which::Anno1800), own.weight(color, Which::Anno117)),
            (0.0, 1.0)
        );
        let pivots = Follow { has_pivots: true, ..own };
        assert_eq!(pivots.weight([0, 1, 255, 0], Which::Anno117), 1.0);
        assert_eq!(pivots.weight([0, 0, 255, 0], Which::Anno117), 0.0);
        assert_eq!(Follow::default().weight(color, Which::Anno1800), 1.0);
    }
}
