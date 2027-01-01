//! How each game cuts the map of its sun's shadow over the view, as numbers: the twin of the reading part of
//! app/shadow_partitions_1800.py and _117.py, where it is told how each place was found. What is done with them is
//! in anno_render::split.
//!
//! A place in an exe counts only while the instruction there is the one that was decoded. When an update has moved
//! it, it is looked for in all code and has to be there once (`Program::located`).
use crate::game::{Game, Which};
use crate::program::Program;
use crate::quality;
use crate::shadow::{find, words};

const ANALYSIS: &str = "data/shaders/fx/shadow.fx";
/// The best level of Shadow, in both games.
const BEST: usize = 4;
/// Up to level 2, and above.
const MODE_1800: [u64; 2] = [0x14F8DCE76, 0x14F8DCD7D];
const SAMPLING: &str = "data/shaders/include/functions_shadow.fxh";
const CULLING: &str = "data/shaders/include/functions_shadow_cull.fxh";

/// What only one game has.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Own {
    /// With so many parts, this one is made shorter by the factor.
    Anno1800 { count: usize, part: usize, factor: f64 },
    /// The last part holds all from *start* on, for the fog; the others end within *share* of the reach.
    Anno117 { share: f64, start: f64, sky_fall: f64, last: Last },
}

/// The four bytes +0x188 of the settings of Anno 117, by the level of Shadow. The first is `cShadowVolumetricCascade`
/// (0x1425e5630) and gives the part more (0x1425e581f); of the others 0x142626e89 asks what is drawn into that part.
/// OPEN: with only the second one, things of the kinds 4 and 6 (trees, rocks) are drawn into it too.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Last {
    /// The last part is the one that holds all. Else it is like the others.
    pub is_whole: bool,
    /// Everything throws its shadow into it.
    pub takes_all: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PartRules {
    pub map_size: u32,
    pub most: usize,
    pub step: f64,
    pub one: f64,
    pub look_range: f64,
    pub look_power: f64,
    pub half: f64,
    /// Room for parts in the shaders.
    pub parts: usize,
    pub farthest: f64,
    pub overlap: f64,
    /// Where two parts overlap, both are seen (SOFT_SHADOW_CASCADE_BLENDING_ENABLED).
    pub is_mixed: bool,
    pub unused: f64,
    pub nearest: f64,
    pub empty_depth: f64,
    pub plane_limit: f64,
    pub margin: f64,
    /// Anno 117: so many cells across and down has the map that says where a shadow can be seen. None: it is not there,
    /// and nothing is left out by it.
    pub cells: Option<u32>,
    pub own: Own,
}

/// How the ends of the parts follow a camera that moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlideRules {
    pub jump: f64,
    pub jump_slope: f64,
    pub turn: f64,
    pub turn_range: f64,
    pub most: f64,
}

/// cBlueNoiseTex: one byte a texel, the top row first. Its values are used as stored: the file has
/// brightness alone in 8 bits, and DirectX has no such format that is unpacked by a curve.
#[derive(Clone, Debug, PartialEq)]
pub struct Noise {
    pub size: [i32; 2],
    pub texels: Vec<u8>,
}

/// What a game adds to the depth of a thing before it asks which part of the map the thing goes into, and what for each
/// metre that the thing is high (FLY_FACTOR). None: NOT FOUND, and each part draws all.
pub fn rise(game: &Game) -> Option<[f64; 2]> {
    let name = match game.which {
        Which::Anno1800 => "data/shaders/fx/model_culler.fx",
        Which::Anno117 => "data/shaders/include/functions_shadow_cull.fxh",
    };
    let text = words(&String::from_utf8_lossy(&game.bytes(name).ok()?));
    let one = |pattern: &str| find(&text, pattern)?.first().copied();
    Some([one("additionalExtentsZ_VS = ( # + FLY_FACTOR")?, one("float FLY_FACTOR = #")?])
}

/// The noise picture of *game*, by the path that its exe names. Err: what is not there.
pub fn noise(game: &Game) -> Result<Noise, String> {
    let program = Program::open(&game.exe())?;
    // lea rdx, [rip+d]: the path, for the function that loads a texture.
    let (address, code, end) = match game.which {
        Which::Anno1800 => (0x141E66874, "488d15????????488d4d40e8????????9048c744244007000000", 7),
        Which::Anno117 => (
            0x1425639CA,
            "c5fa7f4d3f41b831000000488d15????????488d4d2fe8????????90c5f9efc0c5f81145f7",
            18,
        ),
    };
    let path = program.located(address, code).and_then(|(at, code)| {
        program.wide_text((at + end as u64).checked_add_signed(distance(&code, end)?)?)
    });
    let path = path.ok_or("the path of the noise picture")?;
    let shipped = game.pick(&path).ok_or_else(|| path.clone())?;
    bytes_of(&game.bytes(&shipped)?).ok_or(format!("{shipped}: no picture of one byte a texel"))
}

/// The texels of a .dds file with brightness alone, in 8 bits.
pub(crate) fn bytes_of(file: &[u8]) -> Option<Noise> {
    const HEADER: usize = 128;
    const BRIGHTNESS: u32 = 0x2_0000; // DDPF_LUMINANCE
    let number = |at: usize| four(file, at).map(u32::from_le_bytes);
    let is_plain = [number(80)?, number(88)?, number(92)?] == [BRIGHTNESS, 8, 0xFF];
    if !file.starts_with(b"DDS ") || !is_plain {
        return None;
    }
    let size = [number(16)?, number(12)?];
    let count = usize::try_from(u64::from(size[0]) * u64::from(size[1])).ok()?;
    let texels = file.get(HEADER..HEADER.checked_add(count)?)?.to_vec();
    Some(Noise { size: size.map(|own| own as i32), texels })
}

/// Reads and keeps the names of what is not there.
struct Reader<'a> {
    program: Option<&'a Program>,
    analysis: Vec<String>,
    sampling: Vec<String>,
    missing: Vec<String>,
}

impl Reader<'_> {
    fn need<T: Default>(&mut self, name: &str, found: Option<T>) -> T {
        found.unwrap_or_else(|| {
            self.missing.push(name.to_owned());
            T::default() // never used: with something missing there are no rules
        })
    }

    /// The numbers of a line of shadow.fx.
    fn said<const N: usize>(&mut self, name: &str, pattern: &str) -> [f64; N] {
        let found = find(&self.analysis, pattern).and_then(|own| own.try_into().ok());
        self.need(name, found.map(Some)).unwrap_or([0.0; N])
    }

    fn defined(&mut self, name: &str) -> f64 {
        let found = find(&self.sampling, &format!("define {name} #")).map(|own| own[0]);
        self.need(name, found)
    }

    /// Where *code* is, looked for at *address* first, and its bytes; ?? stands for any byte.
    fn code(&mut self, name: &str, address: u64, code: &str) -> Option<(u64, Vec<u8>)> {
        let found = self.program.and_then(|own| own.located(address, code));
        if found.is_none() {
            self.missing.push(name.to_owned());
        }
        found
    }

    /// The number that the load whose four bytes of distance end at *end* takes.
    fn loaded(&mut self, name: &str, address: u64, code: &[u8], end: usize) -> f64 {
        let own = distance(code, end)
            .and_then(|away| address.checked_add(end as u64)?.checked_add_signed(away));
        let found = own
            .and_then(|at| self.program?.exactly(at))
            .map(|raw| f64::from(f32::from_le_bytes(raw)));
        self.need(name, found)
    }

    /// A load at *address*: *form* is all of it before the distance.
    fn load(&mut self, name: &str, address: u64, form: &str) -> f64 {
        let whole = format!("{form}????????");
        let Some((at, code)) = self.code(name, address, &whole) else { return 0.0 };
        self.loaded(name, at, &code, code.len())
    }
}

fn four(code: &[u8], at: usize) -> Option<[u8; 4]> {
    code.get(at..at + 4)?.try_into().ok()
}

fn distance(code: &[u8], end: usize) -> Option<i64> {
    four(code, end.checked_sub(4)?).map(|raw| i64::from(i32::from_le_bytes(raw)))
}

fn whole(own: Option<[u8; 4]>) -> u32 {
    own.map_or(0, u32::from_le_bytes)
}

fn float(own: Option<[u8; 4]>) -> f64 {
    own.map_or(0.0, |raw| f64::from(f32::from_le_bytes(raw)))
}

/// The rules of *game*, and how its parts glide. Err: what was not found; then there is one box for all.
pub fn read(game: &Game) -> Result<(PartRules, GlideRules), Vec<String>> {
    let text = |name: &str| words(&String::from_utf8_lossy(&game.bytes(name).unwrap_or_default()));
    let program = Program::open(&game.exe());
    let mut own = Reader {
        program: program.as_ref().ok(),
        analysis: text(ANALYSIS),
        sampling: text(SAMPLING),
        missing: program.as_ref().err().cloned().into_iter().collect(),
    };
    let (exe, glide) = match game.which {
        Which::Anno1800 => exe_1800(&mut own),
        Which::Anno117 => exe_117(&mut own),
    };
    let [unused] = own.said("UnusedSplit", "partition > = cUsedShadowPartitions ) { return #");
    let [nearest] = own.said("Nearest", "minZ = max ( minZ , #");
    let [plane_limit] = own.said("PlaneLimit", "rDotn < #");
    let [margin] = own.said("Margin", "float zOffset = #");
    let parts = own.defined("SHADOW_MAP_CASCADE_COUNT") as usize;
    let overlap = own.defined("SHADOW_CASCADE_OVERLAP_FACTOR");
    let is_below = quality::shader_is_below(&own.sampling);
    let is_hard = game.which == Which::Anno1800 && own.need("SHADER_QUALITY", is_below);
    let (empty_depth, only) = match game.which {
        Which::Anno1800 => {
            let [empty] = own.said("EmptyDepth", "noTerrain = depthPS > = #");
            let [count, part] =
                own.said("ShortPart", "cUsedShadowPartitions = = # & & partition = = #");
            let [factor] = own.said("ShortFactor", "splitDistanceVS * = #");
            (empty, Own::Anno1800 { count: count as usize, part: part as usize, factor })
        }
        Which::Anno117 => {
            let [empty] = own.said("EmptyDepth", "noTerrain = depthPS < #");
            let [share] = own.said("VolumeShare", "min ( maxZ , # * cShadowMaxDistance");
            let [start] = own.said("VolumeStart", "float prev = #");
            let [sky_fall] = own.said("SkyFall", "dir . y > - #");
            let last = if let Own::Anno117 { last, .. } = exe.own { last } else { Last::default() };
            (empty, Own::Anno117 { share, start, sky_fall, last })
        }
    };
    if own.missing.is_empty() && exe.most > parts {
        own.missing.push(format!("room for {} parts", exe.most));
    }
    if !own.missing.is_empty() {
        return Err(own.missing);
    }
    let rules = PartRules {
        parts,
        overlap,
        is_mixed: !is_hard,
        unused,
        nearest,
        empty_depth,
        plane_limit,
        margin,
        cells: (game.which == Which::Anno117)
            .then(|| cells(&own.analysis, &text(CULLING)))
            .flatten(),
        own: only,
        ..exe
    };
    Ok((rules, glide))
}

/// How csMarkShadowRegions numbers the cells, which IsInShadowPartition has to ask in the same way.
fn cells(marks: &[String], asks: &[String]) -> Option<u32> {
    let one = |text, line| {
        find(text, line).filter(|own| own.iter().all(|cell| *cell == own[0])).map(|own| own[0])
    };
    let own = one(marks, "texelID = posLS . xy * float2 ( # , # )")?;
    let same = [
        one(marks, "( texelID . x + texelID . y * # )"),
        one(asks, "texelMin = # * max"),
        one(asks, "texelMax = # * min"),
        one(asks, "Load ( ( i + j * # )"),
    ];
    (own >= 1.0 && own.fract() == 0.0 && same.iter().all(|other| *other == Some(own)))
        .then_some(own as u32)
}

/// Rules with nothing in them, for what the exe says to go into.
fn empty() -> PartRules {
    PartRules {
        map_size: 0,
        most: 0,
        step: 0.0,
        one: 0.0,
        look_range: 0.0,
        look_power: 0.0,
        half: 0.0,
        parts: 0,
        farthest: 0.0,
        overlap: 0.0,
        is_mixed: false,
        unused: 0.0,
        nearest: 0.0,
        empty_depth: 0.0,
        plane_limit: 0.0,
        margin: 0.0,
        cells: None,
        own: Own::Anno1800 { count: 0, part: 0, factor: 0.0 },
    }
}

/// The level of Shadow that counts; the best is the last.
fn shadow_level(which: Which) -> usize {
    quality::level(which, "Shadow").unwrap_or(BEST).min(BEST)
}

/// Where 0x14f8dcd00 writes the edge of the map (+0x108 or +0x10c, both are the same) and the most parts (+0x120), by
/// the level of Shadow. Some of the numbers are scrambled there: `mov r, [rip+d]; xor r, key`.
const LEVELS_1800: [[(u64, &str); 2]; BEST + 1] = [
    [(0x14F8DCE5B, "c7830c010000"), (0x14F8DCE6C, "c78320010000")],
    [(0x14F8DCE3D, "c7830c010000"), (0x14F8DCE6C, "c78320010000")],
    [(0x14F8DCDFB, "c78308010000"), (0x14F8DCE17, "8b15????????81f2????????899320010000")],
    [(0x14F8DCDDA, "8b0d????????81f1????????898b0c010000"), (0x14F8DCDEC, "c78320010000")],
    [(0x14F8DCDAF, "c7830c010000"), (0x14F8DCDB9, "c78320010000")],
];

/// The quality function 0x14f8dcd00, 0x141ea5510 and the measuring pass 0x141dc1350.
fn exe_1800(own: &mut Reader) -> (PartRules, GlideRules) {
    let level = shadow_level(Which::Anno1800);
    let [map_size, most] = [("MapSize", 0), ("MostParts", 1)].map(|(name, which)| {
        let (address, form) = LEVELS_1800[level][which];
        if form.starts_with("c7") {
            let code = own.code(name, address, &format!("{form}????????"));
            return whole(code.and_then(|(_, code)| four(&code, 6)));
        }
        let kept = own.code(name, address, form).and_then(|(at, code)| {
            let place = (at + 6).checked_add_signed(distance(&code, 6)?)?;
            let kept = u32::from_le_bytes(own.program?.exactly(place)?);
            Some(kept ^ u32::from_le_bytes(four(&code, 8)?))
        });
        own.need(name, kept)
    });
    let mut after = |name: &str, address: u64, form: &str| {
        let code = own.code(name, address, &format!("{form}????????"));
        code.and_then(|(_, code)| four(&code, form.len() / 2))
    };
    let step = float(after("Step", 0x14F8DCD49, "c7811c010000"));
    // The mode is stored scrambled: mov r8d, [rip+d]; xor r8d, key. In this one the shaders fit the parts.
    let mode = own.code("Mode", MODE_1800[usize::from(level > 2)], "448b05????????4181f0????????");
    let mode = mode.and_then(|(at, code)| {
        let place = (at + 7).checked_add_signed(distance(&code, 7)?)?;
        let kept = u32::from_le_bytes(own.program?.exactly(place)?);
        Some(kept ^ u32::from_le_bytes(four(&code, 10)?))
    });
    let wanted = own.code("ShaderMode", 0x141E9E4FB, "83f8??").map(|(_, code)| u32::from(code[2]));
    if mode.is_none() || mode != wanted {
        own.missing.push("the mode in which shaders fit the parts".to_owned());
    }
    let farthest = own.defined("MAX_SHADOW_DISTANCE_WS");
    let rules = PartRules {
        map_size,
        most: most as usize,
        step,
        farthest,
        one: own.load("One", 0x141EA5639, "f3440f1015"),
        look_range: own.load("LookRange", 0x141EA5666, "f30f5e0d"),
        look_power: own.load("LookPower", 0x141EA5672, "f30f100d"),
        half: own.load("Half", 0x141EA56F2, "f30f1035"),
        ..empty()
    };
    let glide = GlideRules {
        jump: own.load("GlideJump", 0x141DC1ABF, "f30f5c05"),
        jump_slope: own.load("GlideJumpSlope", 0x141DC1AE1, "f30f5905"),
        turn: own.load("GlideTurn", 0x141DC1B1C, "f30f5c05"),
        turn_range: own.load("GlideTurnRange", 0x141DC1B24, "f30f5e05"),
        most: own.load("GlideMost", 0x141DC1B3A, "f30f5905"),
    };
    (rules, glide)
}

/// What 0x14a1ebad0 writes for a level of Shadow: the most parts, the edge of the map, the reach and `Last`.
fn level_117(own: &mut Reader) -> (u32, u32, f64, Last) {
    let level = shadow_level(Which::Anno117);
    let mut code =
        |name: &str, address: u64, form: &str| own.code(name, address, form).unwrap_or_default().1;
    // The most parts and the bytes of `Last`, with their places.
    let (parts, [most, last]) = match level {
        0 | 1 => {
            (code("Parts", 0x14A1EBC0C, "ba????????c78188010000????????89917c010000"), [1, 11])
        }
        2 => (
            code(
                "Parts",
                0x14A1EBB93,
                "c7817c010000????????440fb6cac78180010000????????440fb6d2c78188010000????????",
            ),
            [6, 34],
        ),
        _ => (
            code(
                "Parts",
                0x14A1EBB3B,
                "c7817c010000????????ba????????c78188010000????????899164010000440fb6ca440fb6d27415",
            ),
            [6, 21],
        ),
    };
    // The edge of the map and the reach.
    let (map, [edge, reach]) = match level {
        0 => {
            let mut map = code("Map", 0x14A1EBBDF, "41b8????????66c781680100000000");
            map.extend(code("Reach", 0x14A1EBC02, "c78180010000????????ba"));
            (map, [2, 21])
        }
        1 => (
            code("Map", 0x14A1EBBC1, "41b8????????66c781680100000100c78180010000????????"),
            [2, 21],
        ),
        2 => {
            let mut map = code("Map", 0x14A1EBBB9, "41b8????????eb");
            map.extend(code("Reach", 0x14A1EBBA1, "c78180010000????????440fb6d2"));
            (map, [2, 13])
        }
        3 => (code("Map", 0x14A1EBB79, "41b8????????c78180010000????????e9"), [2, 12]),
        _ => (code("Map", 0x14A1EBB64, "41b8????????c78180010000????????e9"), [2, 12]),
    };
    let [is_whole, _, takes_all, _] = four(&parts, last).unwrap_or_default().map(|own| own != 0);
    (
        whole(four(&parts, most)),
        whole(four(&map, edge)),
        float(four(&map, reach)),
        Last { is_whole, takes_all },
    )
}

/// The level of Shadow, the numbers of the parts and the manager's update (installed build of 2026-12).
fn exe_117(own: &mut Reader) -> (PartRules, GlideRules) {
    let step = own.code("Step", 0x14A1EBAFF, "c78178010000????????8b5160");
    let (most, map_size, farthest, last) = level_117(own);
    let mut loads = |names: &[(&str, usize)], address: u64, code: &str| -> Vec<f64> {
        let Some((at, found)) = own.code(names[0].0, address, code) else {
            return vec![0.0; names.len()];
        };
        names.iter().map(|&(name, end)| own.loaded(name, at, &found, end)).collect()
    };
    let look = loads(
        &[("LookRange", 22), ("LookPower", 30)],
        0x1425E57D6,
        "c5fa104334c5fa5fc9c4c17258d0c5ea5e05????????c5fa100d????????c5c25fc0c4c17a5dc0",
    );
    let one = loads(&[("One", 8)], 0x1425E569D, "c57a1005????????48895810");
    let half =
        loads(&[("Half", 17)], 0x1425E5863, "4585f60f84????????c5fa1035????????4889b42410010000");
    let jump = loads(
        &[("GlideJump", 8), ("GlideJumpSlope", 16)],
        0x1425E3ACB,
        "c5fa5c05????????c5fa590d????????c5fa102d????????0fb683????????c5c857f6",
    );
    let turn = loads(
        &[("GlideTurn", 8), ("GlideTurnRange", 16), ("GlideMost", 24)],
        0x1425E3B24,
        "c5f25c15????????c5ea5e05????????c5fa1015????????c5ca5fc0",
    );
    let rules = PartRules {
        step: float(step.and_then(|(_, code)| four(&code, 6))),
        most: most as usize,
        map_size,
        farthest,
        own: Own::Anno117 { share: 0.0, start: 0.0, sky_fall: 0.0, last },
        one: one[0],
        half: half[0],
        look_range: look[0],
        look_power: look[1],
        ..empty()
    };
    let glide = GlideRules {
        jump: jump[0],
        jump_slope: jump[1],
        turn: turn[0],
        turn_range: turn[1],
        most: turn[2],
    };
    (rules, glide)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_plain_picture_is_noise() {
        let mut file = b"DDS ".to_vec();
        file.resize(128, 0);
        for (at, value) in [(12, 1_u32), (16, 3), (80, 0x2_0000), (88, 8), (92, 0xFF)] {
            file[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        assert_eq!(bytes_of(&file), None); // the texels are missing
        file.extend([7, 8, 9]);
        assert_eq!(bytes_of(&file), Some(Noise { size: [3, 1], texels: vec![7, 8, 9] }));
        file[80] = 4;
        assert_eq!(bytes_of(&file), None);
    }

    /// `ANNO_GAMES`: folders with a game, `;` between them. The table of each level, as the code was read by hand.
    #[test]
    #[ignore = "needs the games"]
    fn the_levels_of_the_games() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let edges = [2048, 2560, 3072, 4096, 5120];
            for (level, edge) in edges.into_iter().enumerate() {
                quality::takes(game.which, vec![("Shadow".into(), level)]);
                let (own, _) = read(&game).unwrap();
                println!("{:?} {level}: {own:?}", game.which);
                assert_eq!(own.map_size, edge);
                assert_eq!(own.cells, (game.which == Which::Anno117).then_some(32));
                let most =
                    if game.which == Which::Anno1800 { [2, 2, 3, 3, 4] } else { [2, 2, 3, 4, 4] };
                assert_eq!(own.most, most[level]);
                if let Own::Anno117 { last, .. } = own.own {
                    assert_eq!(own.farthest, [200.0, 250.0, 300.0, 400.0, 500.0][level]);
                    assert_eq!(last, Last { is_whole: level > 1, takes_all: level > 2 });
                }
            }
            quality::takes(game.which, Vec::new());
        }
    }

    #[test]
    fn who_marks_and_who_asks_have_the_same_cells() {
        let marks = "uint2 texelID = posLS.xy * float2(8.0f, 8.0); uint index = (texelID.x + texelID.y * 8) * 4;";
        let asks = |last: &str| {
            format!(
                "texelMin = 8.0 * max(a, b); texelMax = 8.0 * min(c, d); x = Map.Load((i + j * {last}) * 4);"
            )
        };
        assert_eq!(cells(&words(marks), &words(&asks("8"))), Some(8));
        assert_eq!(cells(&words(marks), &words(&asks("9"))), None);
        assert_eq!(cells(&words(""), &words(&asks("8"))), None);
    }

    #[test]
    fn a_distance_ends_where_the_load_does() {
        assert_eq!(distance(&[0, 0xFE, 0xFF, 0xFF, 0xFF], 5), Some(-2));
    }

    #[test]
    fn what_is_missing_is_named() {
        let mut own = Reader {
            program: None,
            analysis: words("a = 2;"),
            sampling: Vec::new(),
            missing: Vec::new(),
        };
        assert_eq!(own.said::<1>("A", "a = #"), [2.0]);
        assert_eq!(own.said::<1>("B", "b = #"), [0.0]);
        own.defined("C");
        assert_eq!(own.missing, ["B", "C"]);
    }
}
