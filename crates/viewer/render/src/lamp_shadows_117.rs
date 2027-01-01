//! The shadow maps of Anno 117's lamps, the twin of app/gl_lamp_shadows_117.py and app/lamp_shadow_glsl_117.py. The
//! numbers and the shader text are the game's (`lamp_shadow_117`).
//!
//! All maps lie in one depth picture. PROVEN (0x14247d860, 0x14247e000, 0x142485740): a lamp has a map of what stands
//! still, which is kept, and, while something that moves is in its reach, one of that. The first is drawn again when the
//! lamp moved or what stands still is another; a frame does 8 squares of these. The second is drawn in each frame, but only
//! for the 4 most important lamps, with 12 squares together. A lamp that moves itself has one map with both, among those 4.
//!
//! A shadow comes and goes in half a second (0x1424849e0). Who is not wanted any more keeps the map until then; where
//! nothing moves any more, that map goes at once (0x14247d6e0, 0x14247dd78).
//!
//! A new map of what stands still waits its turn too, the most important lamp first (0x14247e2f8 to 0x14247e445).
//! CLOSE: one that only changes its size does not wait; there it keeps the old size until its turn.
//! What is in pieces or cut by a show, which no game does, casts from one map for all.
use std::collections::{BTreeSet, HashMap};
use std::f64::consts::FRAC_PI_4;

use anno_files::lamp_light::Shining;
use anno_files::lamp_shadow_117::ShadowRules;

use crate::gl::*;
use crate::lamp_plan_117::{self, Asks, Plan, Tile};
use crate::lamp_seen_117 as seen;
use crate::matrix::Matrix;
use crate::reach::{Reach, Sees, What};
use crate::scene::{Settings, Value};
use crate::targets::{DepthTarget, beside};
use crate::usual;

const OWN: &str = include_str!("../shaders/lamp_shadows_117.glsl");
const POSITIONS: [(&str, &str); 2] =
    [("position", "turned_apart(rest_normal)"), ("v_world", "turned_apart(normal)")];
/// Where plant_wind lets a corner stand, and what lets all of them.
const STANDS: [&str; 2] = ["if (mode == 0 || mode == 8) {", "if (true) {"];
/// What the shipped text of the caster asks for. Where the wind of the game is in the shader, that
/// has brought it already (`shader_text::HEAD`), and a second one does not compile.
const CLAMPS: &str = "float saturate(float x) { return clamp(x, 0.0, 1.0); }\n";
const LIGHT: &str = "        vec3 light_color = intensity * glow.rgb;";
const LIGHTS: &str = "vec3 eval_anno_point_lights(";
const CLIPS: u32 = 4;
const CLIP: u32 = 0x3000;
const SCISSOR: u32 = 0x0C11;
const GREATER: u32 = 0x204;
const GEQUAL: i32 = 0x206;
const DEPTH32F: i32 = 0x8CAC;

/// What the shaders of a model get so that its lamps cast shadows.
#[derive(Clone, Debug)]
pub struct Texts {
    lookup: String,
    caster: String,
}

impl Texts {
    pub fn new(rules: &ShadowRules) -> Self {
        let own = &rules.texts;
        let (head, rest) = OWN.split_once("//@ lookup\n").unwrap_or_default();
        let (lookup, caster) = rest.split_once("//@ caster\n").unwrap_or_default();
        let number =
            |own: &str| if own.contains('.') { own.to_owned() } else { format!("{own}.0") };
        let taps = |own: &(String, String)| format!("{}, {}", number(&own.1), own.0);
        let near = format!("{:?}", own.near);
        let across = (rules.numbers.atlas / rules.numbers.tile).to_string();
        let rows: Vec<String> =
            own.samples.iter().map(|[x, y]| format!("vec4({x:?}, {y:?}, 0.0, 0.0)")).collect();
        let (many, rows) = (rows.len(), rows.join(", "));
        let offsets = format!("const vec4 cShadowSampleOffsets[{many}] = vec4[{many}]({rows});\n");
        let shipped = offsets + &own.lookup.replace("MUL(", "SHADOW_MUL(");
        let axes = own.axes.iter().flatten().map(|[x, y, z]| format!("vec3({x}, {y}, {z})"));
        let lookup = lookup
            .replace("@SHIPPED@", &shipped)
            .replace("@ACROSS@", &across)
            .replace("@NEAR@", &near)
            .replace("@SPOT@", &taps(&own.spot))
            .replace("@POINT@", &taps(&own.point));
        let caster = caster
            .replace("@SHIPPED@", &own.bias)
            .replace("@NEAR@", &near)
            .replace("@AXES@", &axes.collect::<Vec<_>>().join(", "));
        Self { lookup: format!("{head}{lookup}\n"), caster: format!("{head}{caster}\n") }
    }

    /// The scene's fragment shader with those shadows.
    pub fn scene(&self, text: &str) -> String {
        debug_assert!([LIGHT, LIGHTS].iter().all(|own| text.matches(own).count() == 1));
        let shaded = format!(
            "        intensity *= lamp_shadow(p, at);\n        if (intensity <= 0.0) continue;\n{LIGHT}"
        );
        text.replacen(LIGHT, &shaded, 1).replacen(LIGHTS, &format!("{}{LIGHTS}", self.lookup), 1)
    }

    /// The vertex shader of the sun's shadow drawing into the lamps' maps. Nothing sways or ripples in them: the game has
    /// taken both out of `vsLocalShadow` (model_footer.fxh).
    pub fn caster(&self, text: &str) -> String {
        let into = "gl_Position = (u_sun_part < 0 ? u_light_vp : u_sun_into[u_sun_part]) * vec4(";
        let clamps = if text.contains("float saturate(float") { "" } else { CLAMPS };
        let before = format!("{clamps}{}void main() {{", self.caster);
        let mut own = text.replacen("void main() {", &before, 1);
        debug_assert!(own.matches(STANDS[0]).count() == 1);
        own = own.replacen(STANDS[0], STANDS[1], 1);
        for (position, normal) in POSITIONS {
            let new = format!("gl_Position = lamp_projection({position}, {normal});");
            own = own.replacen(&format!("{into}{position}, 1.0);"), &new, 1);
        }
        own
    }
}

/// What a map was drawn with, and in which frame.
#[derive(Clone, Copy, PartialEq)]
struct Drawn {
    tile: Tile,
    from: From,
    what: What,
    changes: u64,
    frame: u64,
}

/// Where a lamp shines from and to; equal while its map stays right.
#[derive(Clone, Copy, PartialEq)]
struct From {
    place: [f64; 3],
    away: [f64; 3],
    reach: f64,
    cone: Option<f64>,
}

impl From {
    fn of(own: &Shining) -> Self {
        let cone = (own.cone[1] > 0.0).then_some(own.cone[0]);
        let away = if cone.is_some() { own.back.map(|at| -at) } else { [0.0; 3] };
        Self { place: own.place, away, reach: own.reach, cone }
    }

    /// Whether the lamp still stands as it did, but for that *slack*.
    fn stands(&self, was: &Self, slack: f64) -> bool {
        let off =
            |own: [f64; 3], was: [f64; 3]| (0..3).any(|axis| (own[axis] - was[axis]).abs() > slack);
        !off(self.place, was.place)
            && !off(self.away, was.away)
            && (self.reach, self.cone) == (was.reach, was.cone)
    }

    fn faces(&self) -> usize {
        if self.cone.is_some() { 1 } else { 6 }
    }
}

/// How much of a shadow is there, and on which way from what since which second.
#[derive(Clone, Copy, Debug)]
struct Fade {
    share: f64,
    from: f64,
    since: f64,
    comes: bool,
}

impl Fade {
    fn new(now: f64) -> Self {
        Self { share: 0.0, from: 0.0, since: now, comes: true }
    }

    /// One picture later (0x1424849e0); *seconds* to come and to go.
    fn goes_on(&mut self, now: f64, comes: bool, seconds: [f64; 2], steep: f64) {
        if self.comes != comes {
            *self = Self { from: self.share, since: now, comes, ..*self };
        }
        let whole = seconds[usize::from(!comes)];
        let way = ((now - self.since) / whole).clamp(0.0, 1.0);
        let done = way * way * (steep - 2.0 * way);
        self.share = (1.0 - done) * self.from + if comes { done } else { 0.0 };
    }

    fn is_done(&self) -> bool {
        self.comes && self.share >= 1.0
    }
}

/// The maps of one model's lamps.
pub struct Shadows {
    rules: ShadowRules,
    plan: Plan,
    atlas: DepthTarget,
    drawn: HashMap<usize, Drawn>,
    fades: HashMap<usize, Fade>,
    /// For a single picture: no shadow is on its way.
    pub at_once: bool,
    /// The second of the clock by which they come and go.
    pub now: f64,
    /// Where each lamp was, those that have moved, and those with a map of what moves.
    was: HashMap<usize, From>,
    wander: BTreeSet<usize>,
    owners: BTreeSet<usize>,
    frame: u64,
    /// A map still shows things where they were: another picture is wanted.
    pub behind: bool,
}

impl Shadows {
    pub fn new(rules: ShadowRules) -> Self {
        let plan = Plan::new(&rules.numbers);
        let (atlas, drawn, was) = (DepthTarget::default(), HashMap::new(), HashMap::new());
        let (wander, owners) = (BTreeSet::new(), BTreeSet::new());
        let (fades, at_once, now) = (HashMap::new(), false, 0.0);
        Self {
            rules,
            plan,
            atlas,
            drawn,
            fades,
            at_once,
            now,
            was,
            wander,
            owners,
            frame: 0,
            behind: false,
        }
    }

    /// Draw what changed of the maps of *lamps*, each with its number, seen from an eye in the picture that the matrix
    /// makes. *changes*: how often something that casts moved, and how often what stands still became another. *reach*:
    /// what moves; None: nobody knows, and one map holds all. *draw* casts with those settings.
    pub fn update(
        &mut self,
        gl: &Gl,
        lamps: &[(usize, Shining)],
        (eye, into): ([f64; 3], &Matrix),
        changes: [u64; 2],
        reach: Option<&Reach>,
        mut draw: impl FnMut(&[(Settings, Sees)]),
    ) -> Result<(), String> {
        let near = self.rules.texts.near;
        let shining: HashMap<usize, From> = lamps
            .iter()
            .map(|(key, own)| (*key, From::of(own)))
            .filter(|(_, own)| own.reach > near)
            .collect();
        let (planes, beyond) = (seen::planes(into), self.rules.numbers.beyond);
        let mut asks: Vec<Asks> = shining
            .iter()
            .map(|(&key, own)| {
                let seen = match own.cone {
                    Some(cone) => seen::cone(&planes, own.place, own.away, own.reach, cone),
                    None => seen::all_around(&planes, own.place, own.reach, beyond),
                };
                Asks {
                    key,
                    place: own.place,
                    reach: own.reach,
                    cone: own.cone,
                    seen,
                    is_wanted: true,
                }
            })
            .collect();
        asks.sort_by_key(|own| own.key);
        let mut maps = self.wanted(&asks, &shining, eye, reach);
        let going = self.going(&maps, &shining, reach);
        maps.extend(going.iter().map(|(&key, &what)| (key, what)));
        let asks: Vec<Asks> = maps
            .keys()
            .map(|&key| (key, asks.binary_search_by_key(&(key / 2), |own| own.key)))
            .filter_map(|(key, at)| {
                Some(Asks { key, is_wanted: !going.contains_key(&key), ..asks[at.ok()?] })
            })
            .collect();
        let is_seen = |own: &(&usize, &Fade)| own.1.share > 0.0 && !self.at_once;
        let seen: BTreeSet<usize> = self.fades.iter().filter(is_seen).map(|own| *own.0).collect();
        self.plan.settle(&asks, eye, &seen);
        if self.atlas.buffer == 0 {
            beside(gl, || self.ready(gl))?;
        }
        let of = |what: What| if what == What::Still { changes[1] } else { changes[0] };
        let rank = |key: usize| {
            let own = asks.iter().find(|own| own.key == key);
            own.map_or(0.0, |own| self.plan.importance(own, eye))
        };
        let ranks: HashMap<usize, f64> =
            self.plan.tiles.keys().map(|&key| (key, rank(key))).collect();
        let chosen = self.stale(&shining, &maps, &ranks, of);
        self.frame += 1;
        let drawn: Vec<(Tile, From, What)> = chosen
            .iter()
            .map(|key| (self.plan.tiles[key], shining[&(key / 2)], maps[key]))
            .collect();
        if !drawn.is_empty() {
            beside(gl, || self.draw(gl, &drawn, &mut draw));
        }
        self.drawn.retain(|key, _| self.plan.tiles.contains_key(key));
        for (key, (tile, from, what)) in chosen.into_iter().zip(drawn) {
            self.drawn
                .insert(key, Drawn { tile, from, what, changes: of(what), frame: self.frame });
        }
        self.fade();
        let slack = self.rules.numbers.slack;
        let waits = self.plan.tiles.keys().any(|key| !self.drawn.contains_key(key));
        let is_old = |(key, own): (&usize, &Drawn)| {
            own.changes != of(own.what) || !shining[&(key / 2)].stands(&own.from, slack)
        };
        self.behind =
            waits || self.drawn.iter().any(is_old) || self.fades.values().any(|own| !own.is_done());
        if let Some(unit) = usual::unit("u_lamp_atlas") {
            gl.glActiveTexture(TEXTURE0 + unit);
            gl.glBindTexture(TEXTURE_2D, self.atlas.texture);
            gl.glActiveTexture(TEXTURE0);
        }
        Ok(())
    }

    /// The maps of what moves that nobody wants any more, but whose shadow is still seen going away.
    fn going(
        &self,
        maps: &HashMap<usize, What>,
        shining: &HashMap<usize, From>,
        reach: Option<&Reach>,
    ) -> HashMap<usize, What> {
        let Some(reach) = reach.filter(|_| !self.at_once) else { return HashMap::new() };
        let still = |(&key, own): (&usize, &Drawn)| {
            let from = shining.get(&(key / 2))?;
            let is_seen = self.fades.get(&key).is_some_and(|own| own.share > 0.0);
            let is_left = key % 2 == 1 && is_seen && !maps.contains_key(&key);
            let moves = own.what == What::All || reach.is_touched(from.place, from.reach);
            (is_left && moves).then_some((key, own.what))
        };
        self.drawn.iter().filter_map(still).collect()
    }

    /// Each shadow a picture further on its way.
    fn fade(&mut self) {
        let (tiles, numbers, now) = (&self.plan.tiles, &self.rules.numbers, self.now);
        self.fades.retain(|key, _| tiles.contains_key(key));
        for &key in tiles.keys().filter(|&key| self.drawn.contains_key(key)) {
            let comes = !self.plan.going.contains(&key);
            let own = self.fades.entry(key).or_insert_with(|| Fade::new(now));
            own.goes_on(now, comes, numbers.fades[key % 2], numbers.steep);
            if self.at_once {
                *own = Fade { share: 1.0, from: 1.0, comes: true, ..*own };
            }
        }
    }

    /// The maps that the lamps want and what goes into each. The number of a lamp twice is its map of what stands still,
    /// one more that of what moves.
    fn wanted(
        &mut self,
        asks: &[Asks],
        shining: &HashMap<usize, From>,
        eye: [f64; 3],
        reach: Option<&Reach>,
    ) -> HashMap<usize, What> {
        let numbers = &self.rules.numbers;
        let was = std::mem::replace(&mut self.was, shining.clone());
        let Some(reach) = reach else {
            self.wander.clear();
            self.owners.clear();
            return asks.iter().map(|own| (2 * own.key, What::All)).collect();
        };
        let has_moved = |own: &Asks| {
            was.get(&own.key).is_some_and(|was| !shining[&own.key].stands(was, numbers.slack))
        };
        self.wander.extend(asks.iter().filter(|own| has_moved(own)).map(|own| own.key));
        let mut ranked: Vec<(bool, f64, &Asks)> = asks
            .iter()
            .map(|own| (!self.owners.contains(&own.key), self.plan.importance(own, eye), own))
            .filter(|own| own.1 > numbers.moving)
            .filter(|(.., own)| {
                self.wander.contains(&own.key) || reach.is_touched(own.place, own.reach)
            })
            .collect();
        // Who has one keeps it before another gets one.
        ranked.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)));
        // A new one waits until those that go away have given their squares back (0x14247dbd0 to 0x14247dbf4).
        let held = |own: &&usize| *own % 2 == 1 && !self.at_once;
        let held: BTreeSet<usize> =
            self.plan.tiles.keys().filter(held).map(|own| own / 2).collect();
        let kept = |own: &usize| shining.get(own).map_or(0, From::faces);
        let (mut lamps, mut taken) = (held.len(), held.iter().map(kept).sum::<usize>());
        let mut squares = 0;
        self.owners.clear();
        for (.., own) in ranked {
            let more = shining[&own.key].faces();
            let is_held = held.contains(&own.key);
            let has_room =
                is_held || lamps < numbers.lamps_a_frame && taken + more <= numbers.squares_a_frame;
            if self.owners.len() < numbers.lamps_a_frame
                && squares + more <= numbers.squares_a_frame
                && has_room
            {
                if !is_held {
                    (lamps, taken) = (lamps + 1, taken + more);
                }
                squares += more;
                self.owners.insert(own.key);
            }
        }
        let still = asks.iter().map(|own| own.key).filter(|own| !self.wander.contains(own));
        let moving = self.owners.iter().map(|own| {
            (2 * own + 1, if self.wander.contains(own) { What::All } else { What::Moving })
        });
        still.map(|own| (2 * own, What::Still)).chain(moving).collect()
    }

    /// The maps of the lamp with that number, for the shader (`lamp_slot`): of what stands still and of what moves.
    pub fn tile(&self, key: usize) -> [f64; 3] {
        let numbers = &self.rules.numbers;
        let across = numbers.atlas / numbers.tile;
        let of = |key: usize| {
            self.drawn.get(&key).zip(self.fades.get(&key)).map_or(
                0.0,
                |(Drawn { tile, .. }, fade)| {
                    let [column, row] = tile.at.map(|own| own / numbers.tile);
                    let above = (tile.size / numbers.tile).ilog2() as i32;
                    f64::from(1 + column + across * (row + across * above))
                        + fade.share.clamp(0.0, 1.0) / 2.0
                },
            )
        };
        [of(2 * key), of(2 * key + 1), 0.0]
    }

    /// The maps that this frame draws. *of*: which changes count for a map.
    fn stale(
        &self,
        shining: &HashMap<usize, From>,
        maps: &HashMap<usize, What>,
        ranks: &HashMap<usize, f64>,
        of: impl Fn(What) -> u64,
    ) -> Vec<usize> {
        let numbers = &self.rules.numbers;
        let (mut chosen, mut new, mut late) = (Vec::new(), Vec::new(), Vec::new());
        for (&key, &tile) in &self.plan.tiles {
            let (what, from) = (maps[&key], &shining[&(key / 2)]);
            match self.drawn.get(&key) {
                Some(own) if own.tile == tile && own.what == what => {
                    if own.changes != of(what) || !from.stands(&own.from, numbers.slack) {
                        // What moves is never late.
                        if key % 2 == 1 { chosen.push(key) } else { late.push((own.frame, key)) }
                    }
                }
                None if key % 2 == 0 => new.push(key),
                // Its old tile may be another's by now.
                _ => chosen.push(key),
            }
        }
        chosen.sort_unstable();
        late.sort_unstable();
        new.sort_by(|a, b| ranks[b].total_cmp(&ranks[a]).then(a.cmp(b)));
        let mut faces = 0;
        for key in new.into_iter().chain(late.into_iter().map(|own| own.1)) {
            faces += shining[&(key / 2)].faces();
            if !self.at_once && faces > numbers.faces_a_frame {
                break;
            }
            chosen.push(key);
        }
        chosen
    }

    fn draw(
        &self,
        gl: &Gl,
        maps: &[(Tile, From, What)],
        draw: &mut impl FnMut(&[(Settings, Sees)]),
    ) {
        gl.glBindFramebuffer(FRAMEBUFFER, self.atlas.buffer);
        gl.glViewport(0, 0, self.atlas.size[0], self.atlas.size[1]);
        gl.glEnable(DEPTH_TEST);
        gl.glDepthMask(1);
        gl.glDisable(BLEND);
        gl.glClearDepth(0.0); // near 1, far 0
        gl.glEnable(SCISSOR);
        for (Tile { at: [x, y], size, .. }, from, _) in maps {
            let [across, down] = lamp_plan_117::shape(from.cone, &self.rules.numbers);
            gl.glScissor(*x, *y, across * size, down * size);
            gl.glClear(DEPTH_BUFFER_BIT);
        }
        gl.glDisable(SCISSOR);
        gl.glClearDepth(1.0);
        gl.glDepthFunc(GREATER);
        (0..CLIPS).for_each(|at| gl.glEnable(CLIP + at));
        let faces = maps.iter().flat_map(|(tile, from, what)| {
            (0..from.faces())
                .map(move |face| (self.face(tile, from, face), self.sees(from, face, *what)))
        });
        draw(&faces.collect::<Vec<_>>());
        (0..CLIPS).for_each(|at| gl.glDisable(CLIP + at));
        gl.glDepthFunc(LESS);
    }

    /// What of the world that face shows.
    fn sees(&self, from: &From, face: usize, what: What) -> Sees {
        let axes = self.rules.texts.axes.get(face).filter(|_| from.cone.is_none());
        let wide = from.cone.map_or(1.0, |own| own.acos().tan());
        let axes = axes.map(|own| own.map(|way| way.map(f64::from)));
        Sees { place: from.place, reach: from.reach, axes, wide, what }
    }

    fn face(&self, tile: &Tile, from: &From, face: usize) -> Settings {
        let whole = f64::from(self.rules.numbers.atlas);
        let half = from.cone.map_or(FRAC_PI_4, f64::acos);
        let size = f64::from(tile.size);
        // cLocalShadowBiasFactor: the width of a texel one metre away.
        let bias = 2.0 * half.tan() / size;
        let ([x, y, z], [ax, ay, az]) = (from.place, from.away);
        let left = (f64::from(tile.at[0]) + (face % 3) as f64 * size) / whole;
        let low = (f64::from(tile.at[1]) + (face / 3) as f64 * size) / whole;
        let which = if from.cone.is_some() { -1.0 } else { face as f64 };
        let rows = [
            [x, y, z, bias],
            [ax, ay, az, 1.0 / half.tan()],
            [left, low, size / whole, from.reach],
            [which, 0.0, 0.0, 0.0],
        ];
        let rows = rows.as_flattened().iter().map(|&own| own as f32).collect();
        vec![("u_lamp_face".into(), Value::Floats(4, rows))]
    }

    fn ready(&mut self, gl: &Gl) -> Result<(), String> {
        let size = [self.rules.numbers.atlas; 2];
        self.atlas.ready(gl, size, true)?;
        gl.glBindTexture(TEXTURE_2D, self.atlas.texture);
        gl.has_flat(TEXTURE_2D, 0, DEPTH32F, size, DEPTH_COMPONENT);
        // cLinearClampCmpSampler; lit where the point is no farther than the map.
        gl.glTexParameteri(TEXTURE_2D, COMPARE_FUNC, GEQUAL);
        Ok(())
    }

    pub fn forget(&mut self, gl: &Gl) {
        self.atlas.forget(gl);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shadow_comes_and_goes_from_where_it_is() {
        let mut own = Fade::new(8.0);
        let mut at = |now: f64, comes: bool| {
            own.goes_on(now, comes, [0.5, 0.5], 3.0);
            (own.share, own.is_done())
        };
        assert_eq!([at(8.0, true), at(8.25, true)], [(0.0, false), (0.5, false)]);
        assert_eq!(
            [at(8.25, false), at(8.5, false), at(8.75, false)].map(|own| own.0),
            [0.5, 0.25, 0.0]
        );
        assert_eq!([at(9.0, true), at(9.5, true)], [(0.0, false), (1.0, true)]);
    }

    #[test]
    fn the_caster_brings_saturate_only_where_the_shader_has_none() {
        let texts = Texts { lookup: String::new(), caster: "// the caster\n".into() };
        let bare = format!("void wind() {{\n    {}\n    }}\n}}\nvoid main() {{\n}}\n", STANDS[0]);
        let windy = format!("{CLAMPS}{bare}");
        let many = |text: &str| texts.caster(text).matches("float saturate(float").count();
        assert_eq!([many(&bare), many(&windy)], [1, 1]);
        assert!(texts.caster(&bare).contains(&format!("{CLAMPS}// the caster\nvoid main() {{")));
    }
}
