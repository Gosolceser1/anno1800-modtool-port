//! The grass and small plants that both games strew over their ground, each by its own prop_sets.xml, its own
//! prop_generate.fx and its own exe. Read again in both exes on 2026-12-31.
//!
//! An island names a set (`Land::plants`). A set has three layers, Large, Medium and Small, each strewn by itself:
//! - **Where.** Anno 1800 `0x141e952a0`, Anno 117 `0x1425c7080` work out the grid and hand it to
//!   `csPropGenerateExecute`: with r = Radius * the factor of the "Object" setting, points lie 2 r apart along x and
//!   sqrt(3) * 0.5 * 2 r * 0.75 along z, every second row r further on: x = 2 r i + r (+ r), z = that * j + r. Anno 117 then
//!   moves each: x += (Rand(x, z) - 0.5) r, z += (Rand(z, x) - 0.5) r, with the new x, Rand(a, b) = frac(sin(a * 12.9898 +
//!   b * 78.233) * 43758.5453). Anno 1800 has that line as a remark only: its plants stand in rows.
//! - **How near to trees.** Round each tree (Anno 1800 `0x141f028c0`, Anno 117 `0x14245e770`) lies a cone, 1 at its middle
//!   and 0 at the larger of its half widths; one lower than 0.4 has none. The cones are added, at most 1, and blurred by
//!   the weights of the shader over a picture of 128 dots for 8 metres. A layer grows where that number, 0 where no cone
//!   is, lies between ThresholdMin / 255 and ThresholdMax / 255.
//! - **Which.** Anno 1800 `0x141f02fa0`, Anno 117 `0x14245f030`: the uppermost material of the ground says its GroundType;
//!   on the second one of the list ("None") grows nothing. H = four rounds of the shader's TeaRand of the whole numbers in
//!   x and z (Anno 117: in 100 x and 100 z). The entries of that GroundType, or of the first ("All"), add up their
//!   Probability; the first whose sum is above H % 100 is taken, and if none is, nothing grows.
//! - **How.** t = (H % 65535) / 65535. Turned by -2 pi t; size (1 - t) MinScaleFactor + t MaxScaleFactor, in Anno 1800
//!   only its height, in Anno 117 all of it.
//! - **Room.** Of the tiles from floor(x - s) to ceil(x + s), the same along z, s how far it reaches, 0.33 have to be
//!   free, else it is left out (Anno 117: `0x142463230`).
//!
//! What a game asks of the height (none under water, none where the slope changes by 35 %) says yes on the even ground that
//! is drawn here. NOT FOUND in Anno 117: how many metres a picture of the cones covers. The code that says it lies above 0x1478ed000, where
//! nobody reads. So its cones are not blurred, which is told; a plant at the edge of a threshold can be one too many or
//! missing there. NOT here: the entries with Vegetate, which grow only where a player has watered or drained the land.
use crate::cfg::{Node, Place};
use crate::game::{Game, Which};
use crate::operands::{float, loads, place as pointed_at, written};
use crate::program::Program;
use crate::shader_text::ShaderText;

const GENERATES: &str = "data/shaders/fx/prop_generate.fx";
const BASICS: &str = "data/shaders/include/functions.fxh";

/// Where the numbers stand in an exe: an address, the bytes there, and where in them the numbers end or begin.
type Spot<const N: usize> = (u64, &'static str, [usize; N]);

struct Spots {
    file: &'static str,
    /// The factor of the highest level of the "Object" setting, written into the settings: 1.0.
    factor: Spot<1>,
    /// 3, under the root.
    three: Spot<1>,
    /// 0.5 and 0.75.
    row: Spot<2>,
    /// 255, by which the thresholds are divided.
    full: Spot<1>,
    /// The least half height of a tree that has a cone.
    tree: Spot<1>,
    /// A whole turn.
    turn: Spot<1>,
    /// How many metres one picture of the cones covers, a whole number. None: NOT FOUND.
    chunk: Option<Spot<1>>,
    /// Probability, MinScaleFactor and MaxScaleFactor of an entry that does not say them.
    entry: Spot<3>,
    /// The share of its tiles that have to be free; Anno 117 has it as a double.
    free: (u64, &'static str, usize),
    /// Anno 117: by what x and z are multiplied before they become whole numbers.
    fine: Option<Spot<1>>,
}

const OF_1800: Spots = Spots {
    file: "data/config/engine/prop_sets/prop_sets.xml",
    factor: (0x1_4F8D_A9B3, "c78188000000????????c7818c000000????????e9", [16]),
    three: (0x1_41E9_54CF, "f30f100d????????f30f5ed00fc6db270f57c00f2ec1", [8]),
    row: (0x1_41E9_5535, "f30f5935????????f30f5c03f3410f59f0f30f5935????????", [8, 25]),
    full: (0x1_41E9_5573, "f30f1015????????488d95e0020000", [8]),
    tree: (0x1_41F0_2B1E, "f30f1035????????4c89a424380100006690", [8]),
    turn: (0x1_41F0_310C, "f3440f103d????????440f29842400010000b801000000", [9]),
    chunk: Some((0x1_4F9C_9024, "448933488d8bf8010000896b04c74308????????8b13", [16])),
    entry: (0x1_41E0_F8C0, "c7434c????????c74350????????c74354????????66897b58", [3, 10, 17]),
    free: (0x1_41F0_30C4, "f3440f101d????????440f29a424c0000000", 9),
    fine: None,
};

const OF_117: Spots = Spots {
    file: "data/base/config/engine/prop_sets.xml",
    factor: (0x1_422A_A455, "ba64000000c783c0000000????????32c9eb", [11]),
    three: (0x1_425C_734D, "c5fa1005????????c5f82ec87734c5fa51c0", [8]),
    row: (0x1_425C_7394, "c5fa5905????????c5fa59cfc5f25925????????488b8c24", [8, 20]),
    full: (0x1_425C_7451, "c5fa101d????????c5fa5ec3c5fa1185f0020000", [8]),
    tree: (0x1_4245_EAE9, "c5fa1035????????458be2453bd5", [8]),
    turn: (0x1_4245_F6CA, "c5ca590d????????c5f25935????????c5f828c6", [8]),
    chunk: None,
    entry: (0x1_4242_578F, "c7424c????????c74250????????c74254????????66c742580000", [3, 10, 17]),
    free: (0x1_4245_F3C7, "c5fb1005????????c5f92fc10f87", 8),
    fine: Some((0x1_4245_F1A9, "c5fa590d????????c5fa2cd1448bc241c1e805", [8])),
};

/// What moves the points of Anno 117: `Rand` of functions.fxh.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Shift {
    by: [f32; 2],
    times: f32,
}

impl Shift {
    fn roll(&self, a: f32, b: f32) -> f32 {
        let own = (a * self.by[0] + b * self.by[1]).sin() * self.times;
        own - own.floor()
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Entry {
    file: String,
    ground: String,
    chance: u32,
    sizes: [f64; 2],
}

#[derive(Clone, Debug, PartialEq)]
struct Layer {
    /// r.
    reach: f64,
    /// Between which numbers of the cones it grows, 0 to 1.
    ends: [f64; 2],
    entries: Vec<Entry>,
}

/// One set of a game with all that says how it is strewn.
#[derive(Clone, Debug, PartialEq)]
pub struct SmallPlants {
    which: Which,
    pub name: String,
    layers: Vec<Layer>,
    /// The first two of the GroundTypes: all of them, and the one on which nothing grows.
    grounds: [String; 2],
    /// How far apart the rows are for r = 1.
    row: f64,
    shift: Option<Shift>,
    /// delta and k of TeaRand.
    keys: [u32; 5],
    fine: f64,
    turn: f64,
    free: f64,
    /// None: NOT FOUND.
    blur: Option<Blur>,
    /// The least half height of a tree that has a cone.
    pub least_tree: f64,
}

#[derive(Clone, Debug, PartialEq)]
struct Blur {
    /// A dot of the picture in metres.
    dot: f64,
    /// Of the dot itself, the next one and so on.
    weights: Vec<f64>,
}

/// A tree, by where it stands and the larger of its half widths.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tree {
    pub at: [f64; 2],
    pub wide: f64,
}

/// One plant.
#[derive(Clone, Debug, PartialEq)]
pub struct Plant<'a> {
    pub file: &'a str,
    pub place: Place,
    /// 0 to 2: Large, Medium, Small.
    pub layer: usize,
}

/// What `strewn` asks of the ground.
pub struct Around<'a> {
    pub trees: &'a [Tree],
    /// The GroundType of the uppermost material there; None: no ground is there.
    pub ground: &'a dyn Fn([f64; 2]) -> Option<&'a str>,
    /// Whether the tile with that corner is free.
    pub is_free: &'a dyn Fn([i32; 2]) -> bool,
    /// How far a file reaches from its middle, in metres.
    pub reaches: &'a dyn Fn(&str) -> f64,
}

fn number(own: &str) -> Result<f64, String> {
    own.trim().trim_end_matches('f').parse().map_err(|_| format!("a number of {GENERATES}: {own}"))
}

fn key(own: &str) -> Result<u32, String> {
    let digits = own.trim().trim_start_matches("0x");
    u32::from_str_radix(digits, 16).map_err(|_| format!("a key of TeaRand in {BASICS}: {own}"))
}

impl SmallPlants {
    /// The set with that *name*. Err: what was NOT FOUND.
    pub fn read(game: &Game, name: &str) -> Result<Self, String> {
        let spots = match game.which {
            Which::Anno1800 => &OF_1800,
            Which::Anno117 => &OF_117,
        };
        let program = Program::open(&game.exe())?;
        let lacks = |what: &str| format!("{what} of the small plants, in the exe");
        let one = |own: &Spot<1>, what: &str| {
            loads(&program, own.0, own.1, own.2).map(|own| own[0]).ok_or_else(|| lacks(what))
        };
        let plain = |own: &Spot<1>, what: &str| {
            written(&program, own.0, own.1, own.2).map(|own| own[0]).ok_or_else(|| lacks(what))
        };
        let factor = float(plain(&spots.factor, "the distance")?);
        let [half, less] = loads(&program, spots.row.0, spots.row.1, spots.row.2)
            .ok_or_else(|| lacks("the rows"))?;
        let row = one(&spots.three, "the rows")?.sqrt() * half * 2.0 * less;
        let full = one(&spots.full, "the thresholds")?;
        let chunk = spots.chunk.as_ref().map(|own| plain(own, "the picture")).transpose()?;
        let chunk = chunk.map(|own| f64::from(u32::from_le_bytes(own)));
        let free =
            Self::share(&program, game.which, spots.free).ok_or_else(|| lacks("the room"))?;
        let [chance, least, most] = written(&program, spots.entry.0, spots.entry.1, spots.entry.2)
            .ok_or_else(|| lacks("an entry"))?;
        let usual = (u32::from_le_bytes(chance), [float(least), float(most)]);

        let [generates, basics] = [GENERATES, BASICS].map(|own| ShaderText::read(game, own));
        let (generates, basics) = (generates?, basics?);
        let dots = number(generates.between("(dtID.x / ", ')')?)?;
        let many = number(generates.between("#define NUM_SAMPLES ", '\n')?)? as usize;
        let weights =
            generates.between("CONST_ARRAY_BEGIN(BLUR_WEIGHTS, float, NUM_SAMPLES)", 'C')?;
        let weights = weights.split(',').map(str::trim).filter(|own| !own.is_empty());
        let weights = weights.map(number).collect::<Result<Vec<_>, _>>()?;
        if weights.len() != many || !generates.code().contains("#define USE_GRADIENT_BLUR") {
            return Err(format!("how {GENERATES} blurs"));
        }
        let shifts = "positionWS.x += (Rand(positionWS.x, positionWS.z) - 0.5) * cCircleRadius;";
        let shift = if generates.code().contains(shifts) {
            let own = basics.between("frac(sin(dot(float2(seed1, seed2), float2(", ';')?;
            let parts: Vec<&str> =
                own.split([',', ')', '*']).map(str::trim).filter(|own| !own.is_empty()).collect();
            let [a, b, times] = parts[..] else { return Err(format!("Rand in {BASICS}")) };
            let by = [number(a)? as f32, number(b)? as f32];
            Some(Shift { by, times: number(times)? as f32 })
        } else {
            None
        };
        let delta = key(basics.between("const uint delta = ", ';')?)?;
        let four = basics.between("const uint k[4]  = {", '}')?;
        let four = four.split(',').map(key).collect::<Result<Vec<_>, _>>()?;
        let [a, b, c, d] = four[..] else { return Err(format!("the keys of TeaRand in {BASICS}")) };

        let all = Node::read(&String::from_utf8_lossy(&game.bytes(spots.file)?));
        let grounds =
            all.find("groundtypes").ok_or_else(|| format!("GroundTypes in {}", spots.file))?;
        let mut grounds = grounds.children.iter().map(|own| own.value("name").to_owned());
        let (Some(every), Some(none)) = (grounds.next(), grounds.next()) else {
            return Err(format!("two GroundTypes in {}", spots.file));
        };
        let set = sets(&all).find(|own| own.value("name") == name);
        let set = set.ok_or_else(|| format!("the set {name} in {}", spots.file))?;
        let layer = |own: &str| {
            let Some(own) = set.child(own) else {
                return Layer { reach: 0.0, ends: [0.0; 2], entries: Vec::new() };
            };
            let of = |name: &str| own.number(name).unwrap_or(0.0);
            let entries = own.children.iter().filter(|own| own.name == "prop");
            let entry = |own: &Node| {
                let ground = own.value("groundtype");
                Some(Entry {
                    file: game.pick(&own.value("filename").replace('\\', "/").to_lowercase())?,
                    ground: if ground.is_empty() { every.clone() } else { ground.to_owned() },
                    chance: own.number("probability").map_or(usual.0, |own| own as u32),
                    sizes: [("minscalefactor", 0), ("maxscalefactor", 1)]
                        .map(|(name, at)| own.number(name).unwrap_or(usual.1[at])),
                })
            };
            let is_wild = |own: &&Node| !matches!(own.value("vegetate"), "1" | "true");
            Layer {
                reach: of("radius") * factor,
                ends: ["thresholdmin", "thresholdmax"].map(|own| of(own) / full),
                entries: entries.filter(is_wild).filter_map(entry).collect(),
            }
        };
        let layers = ["large", "medium", "small"].map(layer).into();
        Ok(Self {
            which: game.which,
            name: name.into(),
            layers,
            grounds: [every, none],
            row,
            shift,
            keys: [delta, a, b, c, d],
            fine: spots.fine.as_ref().map_or(Ok(1.0), |own| one(own, "the hash"))?,
            turn: one(&spots.turn, "the turn")?,
            free,
            blur: chunk.map(|own| Blur { dot: own / dots, weights }),
            least_tree: one(&spots.tree, "the trees")?,
        })
    }

    fn share(program: &Program, which: Which, (at, code, end): (u64, &str, usize)) -> Option<f64> {
        if which == Which::Anno1800 {
            return loads(program, at, code, [end]).map(|own| own[0]);
        }
        let (at, code) = program.located(at, code)?;
        program.exactly(pointed_at(at, &code, end, end)?).map(f64::from_le_bytes)
    }

    /// TeaRand of functions.fxh, its two lines done four times.
    fn hash(&self, [x, z]: [f64; 2]) -> u32 {
        let whole = |own: f64| (own * self.fine) as i32 as u32;
        let (mut a, mut b) = (whole(x), whole(z));
        let [delta, k0, k1, k2, k3] = self.keys;
        let mix = |own: u32, left: u32, right: u32| {
            (own << 4).wrapping_add(left) ^ own.wrapping_add(delta) ^ (own >> 5).wrapping_add(right)
        };
        for _ in 0..4 {
            a = a.wrapping_add(mix(b, k0, k1));
            b = b.wrapping_add(mix(a, k2, k3));
        }
        b
    }

    /// What of it is NOT FOUND.
    pub fn lacks(&self) -> Option<&'static str> {
        self.blur
            .is_none()
            .then_some("how soft the edge round a tree is for small plants: it is sharp")
    }

    /// How near trees are, 0 to 1.
    fn near(&self, [x, z]: [f64; 2], trees: &[Tree]) -> f64 {
        let cone = |at: [f64; 2]| {
            let one = |own: &Tree| {
                (1.0 - (at[0] - own.at[0]).hypot(at[1] - own.at[1]) / own.wide).max(0.0)
            };
            trees.iter().map(one).sum::<f64>().min(1.0)
        };
        let here = cone([x, z]);
        let Some(blur) = self.blur.as_ref().filter(|_| here > 0.0) else { return here };
        let last = blur.weights.len() as i32 - 1;
        let weight = |own: i32| blur.weights[own.unsigned_abs() as usize];
        let (mut all, mut whole) = (0.0, 0.0);
        for (a, b) in (-last..=last).flat_map(|a| (-last..=last).map(move |b| (a, b))) {
            let own = weight(a) * weight(b);
            let at = [x + f64::from(a) * blur.dot, z + f64::from(b) * blur.dot];
            all += own * cone(at);
            whole += own;
        }
        all / whole
    }

    /// The points of a layer between *low* and *high*, as the game finds them everywhere on its map.
    fn points(&self, reach: f64, low: [f64; 2], high: [f64; 2]) -> Vec<[f64; 2]> {
        let apart = [2.0 * reach, self.row * reach];
        // One more on each side: they are moved.
        let [columns, rows] = [0, 1].map(|axis| {
            let of = |own: f64| (own / apart[axis]).floor() as i64;
            of(low[axis]) - 2..=of(high[axis]) + 1
        });
        let point = |i: i64, j: i64| {
            let further = if j.rem_euclid(2) == 1 { reach } else { 0.0 };
            let mut x = (i as f64 * apart[0] + reach + further) as f32;
            let mut z = (j as f64 * apart[1] + reach) as f32;
            if let Some(own) = &self.shift {
                x += (own.roll(x, z) - 0.5) * reach as f32;
                z += (own.roll(z, x) - 0.5) * reach as f32;
            }
            [f64::from(x), f64::from(z)]
        };
        let all = rows.flat_map(|j| columns.clone().map(move |i| (i, j)));
        let is_in = |own: &[f64; 2]| (0..2).all(|at| (low[at]..high[at]).contains(&own[at]));
        all.map(|(i, j)| point(i, j)).filter(is_in).collect()
    }

    /// What grows between *low* and *high*, x and z of the map.
    pub fn strewn(&self, low: [f64; 2], high: [f64; 2], around: &Around) -> Vec<Plant<'_>> {
        let mut found = Vec::new();
        for (number, layer) in self.layers.iter().enumerate() {
            if layer.reach <= 0.0 || layer.entries.is_empty() {
                continue;
            }
            for at in self.points(layer.reach, low, high) {
                let Some(ground) = (around.ground)(at).filter(|own| *own != self.grounds[1]) else {
                    continue;
                };
                let near = self.near(at, around.trees);
                if near < layer.ends[0] || near > layer.ends[1] {
                    continue;
                }
                let hash = self.hash(at);
                let Some(own) = self.chosen(layer, ground, hash) else { continue };
                if self.has_room(at, (around.reaches)(&own.file), around.is_free) {
                    found.push(Plant {
                        file: &own.file,
                        place: self.grown(own, at, hash),
                        layer: number,
                    });
                }
            }
        }
        found
    }

    fn chosen<'a>(&self, layer: &'a Layer, ground: &str, hash: u32) -> Option<&'a Entry> {
        let ground = if ground.is_empty() { &self.grounds[0] } else { ground };
        let mut sum = 0;
        layer.entries.iter().find(|own| {
            let fits = own.ground == self.grounds[0] || own.ground == ground;
            sum += if fits { own.chance } else { 0 };
            fits && own.chance > 0 && hash % 100 < sum
        })
    }

    fn grown(&self, own: &Entry, [x, z]: [f64; 2], hash: u32) -> Place {
        let t = f64::from(hash % 65535) / 65535.0;
        let size = (1.0 - t) * own.sizes[0] + t * own.sizes[1];
        let (sin, cos) = (t * self.turn / 2.0).sin_cos();
        let scale = match self.which {
            Which::Anno1800 => [1.0, size, 1.0],
            Which::Anno117 => [size; 3],
        };
        Place { position: [x, 0.0, z], rotation: [0.0, -sin, 0.0, cos], scale }
    }

    fn has_room(&self, at: [f64; 2], reach: f64, is_free: &dyn Fn([i32; 2]) -> bool) -> bool {
        let [across, along] =
            at.map(|own| (own - reach).floor() as i32..(own + reach).ceil() as i32);
        let tiles = along.flat_map(|z| across.clone().map(move |x| [x, z]));
        let (many, free) =
            tiles.fold((0, 0), |(many, free), own| (many + 1, free + i32::from(is_free(own))));
        many == 0 || f64::from(free) / f64::from(many) >= self.free
    }

    /// How many plants of each entry there are on *metres* square metres of one *ground* without a tree, worked out by hand:
    /// a point for each 2 r * row r, and of these Probability / 100. By layer and file.
    pub fn expected(&self, ground: &str, metres: f64) -> Vec<(usize, &str, f64)> {
        let mut found = Vec::new();
        for (number, layer) in self.layers.iter().enumerate() {
            if layer.reach <= 0.0 || layer.ends[0] > 0.0 {
                continue;
            }
            let points = metres / (2.0 * layer.reach * self.row * layer.reach);
            let mut left = 100;
            for own in &layer.entries {
                if own.ground == self.grounds[0] || own.ground == ground {
                    let share = own.chance.min(left);
                    left -= share;
                    found.push((number, own.file.as_str(), points * f64::from(share) / 100.0));
                }
            }
        }
        found
    }

    pub fn told(&self) -> String {
        let one = |own: &Layer| {
            format!(
                "r {} m, trees {:.3} to {:.3}, {} kinds",
                own.reach,
                own.ends[0],
                own.ends[1],
                own.entries.len()
            )
        };
        let all: Vec<_> = self.layers.iter().map(one).collect();
        format!("small plants of the set {}: {}", self.name, all.join("; "))
    }
}

fn sets(all: &Node) -> impl Iterator<Item = &Node> {
    let list = all.find("propsets").unwrap_or(all);
    list.children.iter().filter(|own| own.name == "propset")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain() -> SmallPlants {
        let entry = |file: &str, ground: &str, chance| Entry {
            file: file.into(),
            ground: ground.into(),
            chance,
            sizes: [1.0, 2.0],
        };
        let entries = vec![entry("a", "Grass", 30), entry("b", "Soil", 50), entry("c", "All", 20)];
        SmallPlants {
            which: Which::Anno1800,
            name: "one".into(),
            layers: vec![Layer { reach: 0.5, ends: [0.0, 0.1], entries }],
            grounds: ["All", "None"].map(str::to_owned),
            row: 1.5,
            shift: None,
            keys: [5, 1, 2, 3, 4],
            fine: 100.0,
            turn: 6.0,
            free: 0.33,
            blur: Some(Blur { dot: 0.1, weights: vec![0.5, 0.25] }),
            least_tree: 0.4,
        }
    }

    #[test]
    fn plants_grow_on_their_ground_beside_trees_and_buildings() {
        let own = plain();
        let grows = |ground: Option<&'static str>, trees: &[Tree], is_free: bool| {
            let around =
                Around { trees, ground: &|_| ground, is_free: &|_| is_free, reaches: &|_| 0.3 };
            own.strewn([0.0; 2], [40.0; 2], &around)
        };
        assert!(grows(None, &[], true).is_empty() && grows(Some("None"), &[], true).is_empty());
        assert!(grows(Some("Grass"), &[], false).is_empty());
        let all = grows(Some("Grass"), &[], true);
        assert!(all.iter().any(|own| own.file == "a") && all.iter().any(|own| own.file == "c"));
        assert!(all.iter().all(|own| own.file != "b"));
        let near = grows(Some("Grass"), &[Tree { at: [20.0, 20.0], wide: 5.0 }], true);
        let far =
            |own: &Plant| (own.place.position[0] - 20.0).hypot(own.place.position[2] - 20.0) > 4.0;
        assert!(near.len() < all.len() && near.iter().all(far));
    }

    #[test]
    #[ignore = "needs the installed games: ANNO_GAMES"]
    fn each_game_strews_as_densely_as_its_file_says() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let file = if game.which == Which::Anno117 { OF_117.file } else { OF_1800.file };
            let all = Node::read(&String::from_utf8_lossy(&game.bytes(file).unwrap()));
            for name in sets(&all).map(|own| own.value("name")) {
                let own = SmallPlants::read(&game, name).unwrap();
                println!("{:?} {}", game.which, own.told());
                for ground in ["Grass", "Bushes", "Soil"] {
                    let around = Around {
                        trees: &[],
                        ground: &|_| Some(ground),
                        is_free: &|_| true,
                        reaches: &|_| 0.0,
                    };
                    let found = own.strewn([100.0; 2], [300.0; 2], &around);
                    let wanted = own.expected(ground, 200.0 * 200.0);
                    let sum: f64 = wanted.iter().map(|own| own.2).sum();
                    println!("  {ground}: {} plants, by hand {sum:.0}", found.len());
                    assert!((found.len() as f64 - sum).abs() <= 0.04 * sum + 30.0);
                }
            }
            let set = if game.which == Which::Anno117 { "ls_heartlands_01" } else { "Moderate" };
            let own = SmallPlants::read(&game, set).unwrap();
            println!("{own:#?}");
        }
    }
}
