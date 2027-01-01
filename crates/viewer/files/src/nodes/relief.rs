//! Depth by a map of heights, for Blender: `ParallaxOcclusionMapping` of functions_parallax.fxh as steps (`Finished`). It
//! goes along the look into the surface until it is below a height of the map, and all pictures are read there.
//!
//! What stands before its loop is one list of steps, what the loop does each time another: Blender has a loop of its own
//! for that. All numbers and formulas are those of the source, also how the depth fades with the distance.
use super::source::{block, function, preprocessed};
use super::work::{Shader, Thing};
use super::{Finished, Input, NotFound};
use crate::game::{Game, Which};
use crate::json::Json;
use crate::material::Material;
use crate::shaders::code_of;
use crate::shadow::{find, words};

const PARALLAX: &str = "include/functions_parallax.fxh";
/// Anno 1800 calls it here, Anno 117 beside it.
const CALLS_1800: &str = "fx/model_pbr.fx";
const NAME: &str = "ParallaxOcclusionMapping";
const LOOP: &str = "while (curSample < numSamples)";
/// What the call is given: from the first of these to the end of the statement that begins with the second.
const FADES: [&str; 2] = ["const float maxParallaxDistance", "parallaxScale ="];
/// Anno 117 tells the graphics card there which size of the picture it reads.
const FEEDBACK: [&str; 2] = ["Texture2D", "TextureFeedbackUniform("];
const CAMERA_117: &str = "cCameraBuffer[CAMERA_JITTERED].CamPosition.xyz";

/// What the loop changes, and whether it has ended; how many numbers each is.
const CHANGES: [(&str, usize); 7] = [
    ("curSample", 1),
    ("curHeight", 1),
    ("curHeightSample", 1),
    ("lastHeightSample", 1),
    ("curOffset", 2),
    ("lastOffset", 2),
    ("done", 1),
];
/// What it reads besides.
const READS: [(&str, usize); 4] =
    [("numSamples", 1), ("stepSize", 1), ("maxOffset", 2), ("texCoord", 2)];

const LOOK: &str = "float3 viewWS = PositionWS - cCamPosition;
    float3 viewTS = normalize(float3(dot(viewWS, TangentWS), dot(viewWS, BitangentWS),
        dot(viewWS, NormalWS)));
    float2 texCoord = TexCoord.xy; float done = 0.0; float parallaxScale = 0.0;";

/// What a material says of its depth: how deep it is, and its map of heights. None: it has none, or the shader of a decal
/// works it out, which squeezes the look by the shape of its square.
pub fn of(own: &Material) -> Option<(f64, &str)> {
    let file = own.layers.height.as_deref()?;
    own.layers.relief.filter(|_| !own.effect.contains("decal")).map(|own| (own.scale, file))
}

pub struct Relief {
    before: Finished,
    each: Finished,
    /// The least and most steps into a depth of 1.
    samples: [f64; 2],
    /// Beyond its edges the map goes on with those (Anno 1800), else it begins again.
    ends_at_edge: bool,
}

fn missing(what: &str) -> NotFound {
    NotFound(format!("{what} in {PARALLAX}"))
}

/// *code* without what stands from the first of *ends* to the end of the statement with the second.
fn without(code: &str, ends: [&str; 2]) -> String {
    let cut = || {
        let from = code.find(ends[0])?;
        let last = from + code[from..].find(ends[1])?;
        Some((from, last + code[last..].find(';')? + 1))
    };
    cut().map_or(code.into(), |(from, to)| format!("{}{}", &code[..from], &code[to..]))
}

fn outputs(
    shader: Shader,
    found: &[(String, Thing)],
    names: impl Iterator<Item = &'static str>,
) -> Result<Finished, NotFound> {
    let own = |name: &'static str| {
        let own = found.iter().rev().find(|own| own.0 == name).and_then(|own| own.1.input());
        Ok((name, own.ok_or_else(|| missing(name))?))
    };
    let all: Vec<_> = names.map(own).collect::<Result<_, NotFound>>()?;
    Ok(shader.program.finished(all))
}

impl Relief {
    pub fn read(game: &Game) -> Result<Self, NotFound> {
        let is_117 = game.which == Which::Anno117;
        let code = |name: &str| {
            let own = game.bytes(&format!("data/shaders/{name}")).map_err(NotFound)?;
            let own = code_of(&String::from_utf8_lossy(&own));
            Ok::<_, NotFound>((
                words(&own),
                preprocessed(
                    &own,
                    &[
                        "true",
                        "VIEW_DEPENDENT_SAMPLING",
                        "NORMAL_ENABLED",
                        "PARALLAX_MAPPING_ENABLED",
                        "HEIGHT_MAP_ENABLED",
                    ],
                ),
            ))
        };
        let (all, parallax) = code(PARALLAX)?;
        let range = find(&all, "PARALLAX_SCALE_RANGE #").and_then(|own| own.first().copied());
        let range = range.ok_or_else(|| missing("PARALLAX_SCALE_RANGE"))?;
        let own = function(&parallax, NAME)?;
        let (inside, starts) = (own.find('{'), own.find(LOOP));
        let (inside, starts) = inside.zip(starts).ok_or_else(|| missing(LOOP))?;
        let head = without(&own[inside + 1..starts], FEEDBACK);
        let body = own[starts..].find('{').map(|at| starts + at);
        let body = body.and_then(|at| block(&own, at, at + 1)).ok_or_else(|| missing(LOOP))?;
        let (turns, breaks) = (body.matches("++curSample").count(), body.matches("break;").count());
        if (turns, breaks) != (1, 1) {
            return Err(missing("a loop as it is known"));
        }
        let samples = find(&words(&head), "MIN_SAMPLES = # ; const float MAX_SAMPLES = #");
        let samples = samples.ok_or_else(|| missing("MIN_SAMPLES, MAX_SAMPLES"))?;
        let calls = if is_117 { parallax.clone() } else { code(CALLS_1800)?.1 };
        let fades = calls.find(FADES[0]).and_then(|from| {
            let last = from + calls[from..].find(FADES[1])?;
            Some(&calls[from..=last + calls[last..].find(';')?])
        });
        let fades = fades.ok_or_else(|| missing(FADES[0]))?;
        let fades =
            fades.replace(CAMERA_117, "cCamPosition").replace("input.PositionWS", "PositionWS");

        let new = || -> Result<Shader, NotFound> {
            let mut shader = Shader::new("", Vec::new())?;
            shader.knows("PARALLAX_SCALE_RANGE", Thing::number(range));
            shader.knows("tex", Thing::Named("cHeightMap".into()));
            Ok(shader)
        };
        let place = |shader: &mut Shader, what: &'static str, name: &str, size| {
            let own = shader.program.step(what, vec![Input::Name(name.into())]);
            (name.to_string(), Thing::unknown(size, own))
        };
        let mut shader = new()?;
        let (name, own) = place(&mut shader, "setting", "cParallaxScale", 1);
        shader.knows(&name, own);
        let scope =
            ["PositionWS", "cCamPosition", "TangentWS", "BitangentWS", "NormalWS", "TexCoord"]
                .map(|name| place(&mut shader, "place", name, 3));
        let text = format!("{{ {LOOK} {fades} float scale = parallaxScale; {head} }}");
        let found = shader.run(&text, scope.into())?;
        let names = || CHANGES.iter().map(|own| own.0);
        let before = outputs(shader, &found, names().chain(READS.iter().map(|own| own.0)))?;

        let mut shader = new()?;
        let scope = CHANGES.iter().chain(&READS);
        let scope = scope.map(|&(name, size)| place(&mut shader, "place", name, size)).collect();
        let body = body.replace("++curSample", "curSample += 1.0").replace("break;", "done = 1.0;");
        let text = format!(
            "{{ float running = 0.0; if (curSample < numSamples) {{ running = 1.0 - done; }}
            if (running > 0.0) {body} }}"
        );
        let found = shader.run(&text, scope)?;
        let each = outputs(shader, &found, names())?;
        Ok(Self {
            before,
            each,
            samples: [samples[0], samples[1]],
            ends_at_edge: body.contains("cLinearClampSampler"),
        })
    }

    /// As the scripts of Blender read it.
    pub fn told(&self) -> Json {
        let steps = |own: &Finished| Json::Object(own.json().into());
        let names = CHANGES.iter().map(|own| Json::from(own.0));
        Json::Object(vec![
            ("before".into(), steps(&self.before)),
            ("each".into(), steps(&self.each)),
            ("changes".into(), Json::from_iter(names)),
            ("samples".into(), Json::from_iter(self.samples)),
            ("endsAtEdge".into(), self.ends_at_edge.into()),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_piece_is_cut_out() {
        assert_eq!(without("a; T b = c; F(d); e;", ["T b", "F("]), "a;  e;");
        assert_eq!(without("a;", ["T b", "F("]), "a;");
    }

    #[test]
    #[ignore = "needs the games"]
    fn the_shipped_relief_gives_the_steps() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let own = Relief::read(&game).unwrap_or_else(|own| panic!("{own}"));
            println!("RELIEF {:?} {:?} {}", game.which, own.samples, own.ends_at_edge);
            println!("RELIEF before {:?} {:?}", own.before.steps, own.before.outputs);
            println!("RELIEF each {:?} {:?}", own.each.steps, own.each.outputs);
        }
    }
}
