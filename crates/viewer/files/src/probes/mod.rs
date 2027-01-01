//! The light around buildings as the games keep it: probe grids and their sum. The twin of app/probe_volume.py,
//! app/probe_scene.py, app/probe_shader_numbers.py and the two app/probe_rules_*.py.
//!
//! Both games ship, beside an object, a small grid that says from which side and how much the object covers the sky
//! (occlusion) and what it throws back of the sun (irradiance red, green, blue): four numbers each, one plain and three
//! along the axes. The engine adds the grids of all objects into one volume that follows the ground, one cell a metre,
//! and every surface looks its darkening up there.
//!
//! As both games do it (1800 0x141e88e10 and 0x141e89810, 117 0x14ad46dd0): an object whose .cfg has the skip flag or
//! is too low adds nothing, and neither does anything its file holds; else it adds the grid in the .bfg beside its
//! .cfg, and so does every .cfg it is made of. Props inside a .cfg add none.
mod grid;
mod rules_117;
mod rules_1800;
mod sum;

use std::collections::{BTreeSet, HashMap};

use crate::cfg::Place;
use crate::game::{Game, Which};
use crate::shaders::{code_of, included, set_always};
use crate::shadow::{find, words};

pub use grid::Grid;
pub use sum::Volume;

const LIGHTING: &str = "data/shaders/include/functions_lighting_base.fxh";
const PROBE: &str = "data/shaders/include/functions_probe.fxh";
const RANDOM: &str = "data/shaders/include/functions_random.fxh";

/// What a material takes of it (`u_probe_use`).
pub const DARKENING: i32 = 1;
pub const REFLECTIONS: i32 = 2;
pub const BOUNCE: i32 = 4;
pub const OWN_NORMAL: i32 = 8;

/// One game's numbers. Every one was read; none is a default.
#[derive(Clone, Debug, PartialEq)]
pub struct ProbeRules {
    pub which: Which,
    /// cLSAOFactor and cLSAOMaximum.
    pub strength: f64,
    pub maximum: f64,
    /// Reflections are darkened too.
    pub reflections: bool,
    /// cGIFactor; 0: this game never shows it.
    pub bounce: f64,
    /// cProbeFading: the distance from the looked-at point, and the width.
    pub fade: [f64; 2],
    pub layers: usize,
    /// What the largest byte stands for, of the four numbers, and that byte.
    pub ranges: [f64; 4],
    pub steps: f64,
    /// The grids are kept as bytes before they are added.
    pub rounds_grids: bool,
    /// The four occlusion numbers of level ground.
    pub ground: [f64; 4],
    /// The RenderPropertyFlags of an object that adds no grid, and half the height it needs to add one.
    pub skip_flag: u32,
    pub least_height: f64,
    pub look: LookUp,
}

/// The numbers that only the shipped shaders have. The two texts are alike but not taken for so.
#[derive(Clone, Debug, PartialEq)]
pub struct LookUp {
    /// PROBE_SAMPLE_OFFSET, and what a sample is raised by.
    pub offset: f64,
    pub lift: f64,
    /// The weight of the three directional numbers in reflections.
    pub boost: f64,
    /// The sun's shadow for the bounced light: the radius in texels and the samples.
    pub radius: f64,
    pub samples: f64,
    /// The two numbers of RandomFromPos, which turns those samples.
    pub random: [f64; 2],
}

impl ProbeRules {
    /// Err: what was NOT FOUND; then there is no soft darkening around buildings.
    pub fn read(game: &Game) -> Result<Self, String> {
        let look = LookUp::read(game)?;
        match game.which {
            Which::Anno1800 => rules_1800::read(game, look),
            Which::Anno117 => rules_117::read(game, look),
        }
    }

    /// The `u_probe_use` of what the shader file *effect* draws. *is_bare*: water, glass, or it is seen through and is
    /// no decal. Anno 117 gives those nothing: model_glass.fx, model_water.fx and functions_pbr.fxh
    /// SetModelPbrBrdfFlags (BRDF_FLAG_DISABLE_AO and _GI).
    pub fn takes(&self, defines: &BTreeSet<String>, is_bare: bool) -> i32 {
        if self.which == Which::Anno117 && is_bare {
            return 0;
        }
        let has = |name: &str| defines.contains(name);
        let mut own = 0;
        if self.strength > 0.0 && !has("DISABLE_LSAO_SAMPLING") {
            own = DARKENING;
            if self.reflections && !has("DISABLE_LSSO_SAMPLING") {
                own |= REFLECTIONS;
            }
            if has("BRDF_ENABLE_PER_VERTEX_LIGHTING") {
                own |= OWN_NORMAL;
            }
        }
        if self.bounce > 0.0 && !has("DISABLE_GLOBAL_ILLUMINATION") {
            own |= BOUNCE;
        }
        own
    }
}

impl LookUp {
    fn read(game: &Game) -> Result<Self, String> {
        let text =
            |file: &str| Ok::<_, String>(code_of(&String::from_utf8_lossy(&game.bytes(file)?)));
        let (lighting, probe, random) =
            (words(&text(LIGHTING)?), words(&text(PROBE)?), words(&text(RANDOM)?));
        let one = |file: &str, own: &[String], pattern: &str| {
            find(own, pattern).ok_or_else(|| format!("in {file}: {pattern}"))
        };
        let range = |name| one(PROBE, &probe, &format!("{name} float4 ( # , # , # , # )"));
        if range("OCCLUSION_SH_RANGE")? != range("IRRADIANCE_SH_RANGE")? {
            return Err("one range for OCCLUSION_SH_RANGE and IRRADIANCE_SH_RANGE".into());
        }
        let height = "terrainHeight = SampleTerrainHeightMap (";
        let from = lighting
            .windows(4)
            .position(|own| own.join(" ") == height)
            .ok_or(format!("in {LIGHTING}: {height}"))?;
        let line = lighting[from..]
            .iter()
            .position(|own| own == ";")
            .map_or(&lighting[..0], |end| &lighting[from..=from + end]);
        let turns = random
            .iter()
            .position(|own| own == "RandomFromPos")
            .map_or(&random[..0], |at| &random[at..]);
        Ok(Self {
            offset: one(PROBE, &probe, "PROBE_SAMPLE_OFFSET #")?[0],
            lift: one(LIGHTING, line, ") - # ;")?[0],
            boost: one(LIGHTING, &lighting, "dirBoost = # ;")?[0],
            radius: one(LIGHTING, &lighting, "GI_SHADOW_RADIUS #")?[0],
            samples: one(LIGHTING, &lighting, "GI_SHADOW_SAMPLES #")?[0],
            random: [
                one(RANDOM, turns, "p3 = frac ( p3 * # )")?[0],
                one(RANDOM, turns, "dot ( p3 , p3 . yzx + # )")?[0],
            ],
        })
    }
}

/// What the shader file *effect* and the files that it includes itself define whatever their conditions say.
pub fn defines(game: &Game, effect: &str) -> Option<BTreeSet<String>> {
    let read = |file: &str| Some(code_of(&String::from_utf8_lossy(&game.bytes(file).ok()?)));
    let own = read(effect)?;
    let mut found = set_always(&own);
    for name in included(&own) {
        let folders = ["data/shaders/include", "data/shaders/fx"];
        if let Some(code) =
            folders.iter().find_map(|folder| read(&format!("{folder}/{}", name.to_lowercase())))
        {
            found.extend(set_always(&code));
        }
    }
    Some(found)
}

/// A .cfg that an object is made of, in the order of the walk: a file after the one that holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct Standing {
    pub cfg: String,
    pub place: Place,
    /// 0: the object's own file, 1: a file of that, ...
    pub depth: usize,
    /// The ground's height seen from it.
    pub ground: f64,
}

/// The sum of the grids of all that is *standing*. Also what could not be read.
pub fn volume(game: &Game, standing: &[Standing], rules: &ProbeRules) -> (Volume, Vec<String>) {
    let (mut found, mut wrong) = (Vec::new(), Vec::new());
    let mut kept: HashMap<String, Option<usize>> = HashMap::new();
    let mut grids = Vec::new();
    let mut skipped = None; // the depth of the .cfg whose files are left out
    for own in standing {
        if skipped.is_some_and(|depth| own.depth > depth) {
            continue;
        }
        skipped = None;
        let text = game.bytes(&own.cfg).unwrap_or_default();
        let mut world = own.place.matrix();
        if !takes_part(&String::from_utf8_lossy(&text), sum::even_scale(&world), rules) {
            skipped = Some(own.depth);
            continue;
        }
        let file =
            own.cfg.rsplit_once('.').map_or(own.cfg.as_str(), |own| own.0).to_owned() + ".bfg";
        let number = *kept.entry(file).or_insert_with_key(|file| {
            let grid = match Grid::read(&game.bytes(file).ok()?) {
                Ok(grid) => grid?,
                Err(why) => {
                    wrong.push(format!("{file}: {why}"));
                    return None;
                }
            };
            grids.push(if rules.rounds_grids { grid.rounded(rules) } else { grid });
            Some(grids.len() - 1)
        });
        if let Some(number) = number {
            world[13] = -own.ground;
            found.push((number, world));
        }
    }
    let placed: Vec<_> = found.iter().map(|(number, world)| (&grids[*number], *world)).collect();
    (Volume::new(&placed, rules), wrong)
}

fn takes_part(text: &str, scale: f64, rules: &ProbeRules) -> bool {
    let flags =
        field(text, "RenderPropertyFlags").and_then(|own| own.parse::<i64>().ok()).unwrap_or(0);
    let mut heads = text.split("<Config>");
    let height =
        heads.nth(1).and_then(|own| field(own, "Extent.y")?.parse::<f64>().ok()).unwrap_or(0.0);
    flags as u32 & rules.skip_flag == 0 && height * scale >= rules.least_height
}

fn field<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    Some(text.split_once(&format!("<{name}>"))?.1.split_once("</")?.0.trim())
}
