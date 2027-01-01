//! The LIGHT entries of a .cfg: the lamps, fires and shining windows of an object, as the file says them. How bright
//! that is on a surface is not here.
//!
//! PROVEN: the reader of an entry is 0x141ca2c40 in Anno1800.exe and 0x1423311c0 in Anno117.exe. What it does not find
//! stays as the entry was made (0x141ca29a0, 0x142330eb0), and that is read from the exe here (`Unsaid`).
//! Width, Height, AnimateOffset, AnimateSpeed, NoFog and DoubleSided are read by Anno 117 only.
use crate::cfg::{Node, Place};
use crate::game::{Game, Which};
use crate::gate::{Gate, shaded};
use crate::parts::Hung;
use crate::program::Program;
use crate::sequence::State;
use crate::turning::Turn;

const MADE_1800: (u64, &str) = (
    0x141CA29D9,
    "0f 28 05 ?? ?? ?? ?? 0f 11 43 78 c7 43 70 ?? ?? ?? ?? f3 0f 10 05 ?? ?? ?? ?? c7 43 74 ?? ?? ?? ?? \
     e8 ?? ?? ?? ?? f3 0f 11 83 88 00 00 00 f3 0f 10 05 ?? ?? ?? ?? e8 ?? ?? ?? ?? f3 0f 11 83 8c 00 00 00 \
     e8 ?? ?? ?? ?? 48 8d 8b a0 00 00 00 f3 0f 11 83 98 00 00 00 40 88 bb 90 00 00 00 48 8b c1 \
     89 bb 94 00 00 00 c7 83 c8 00 00 00 ?? ?? ?? ?? 48 89 bb c0 00 00 00 48 83 79 18 08 72 03 48 8b 01 \
     48 89 79 10 48 8d 15 ?? ?? ?? ?? 45 33 c0 66 89 38 e8 ?? ?? ?? ?? 48 8d 8b d0 00 00 00 \
     c6 83 e8 00 00 00 ??",
);
const MADE_117: (u64, &str) = (
    0x142330EE8,
    "c5 fa 6f 05 ?? ?? ?? ?? c5 f8 11 83 ac 00 00 00 c5 fa 10 05 ?? ?? ?? ?? 48 89 bb 80 00 00 00 \
     89 bb a0 00 00 00 c7 83 a4 00 00 00 ?? ?? ?? ?? c7 83 a8 00 00 00 ?? ?? ?? ?? e8 ?? ?? ?? ?? \
     c5 fa 11 83 bc 00 00 00 c5 fa 10 05 ?? ?? ?? ?? e8 ?? ?? ?? ?? c5 fa 11 83 c0 00 00 00 \
     89 bb c4 00 00 00 48 8d 8b 88 00 00 00 48 c7 83 c8 00 00 00 ?? ?? ?? ?? 33 d2 \
     c7 83 d0 00 00 00 ?? ?? ?? ?? 48 c7 83 d4 00 00 00 ?? ?? ?? ?? 48 89 bb dc 00 00 00 \
     c7 83 e4 00 00 00 ?? ?? ?? ?? c7 83 e8 00 00 00 ?? ?? ?? ??",
);

/// Where a key of ColorGraph gets its first values: when, red, green and blue, and behind them the strength.
const KEY_1800: (u64, &str) = (
    0x141CF8159,
    "0f 28 05 ?? ?? ?? ?? 0f 11 45 af c7 45 bf ?? ?? ?? ?? 80 bb 91 00 00 00 00 74 0b 48 83 7b 20 00",
);
const KEY_117: (u64, &str) = (
    0x14233AE71,
    "c5 fa 6f 3d ?? ?? ?? ?? c5 7a 10 05 ?? ?? ?? ?? 4c 8b e7 48 8b 7f 30 c4 c1 78 10 74 24 08",
);

/// What an entry has where its file is silent. All else is 0, or off: the same code stores that.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Unsaid {
    color: [f64; 4],
    range: f64,
    falloff: f64,
    inner: f64,
    outer: f64,
    graph_seconds: f64,
    lights_surfaces: bool,
    /// A key of ColorGraph: when, and red, green, blue and strength.
    key: (f64, [f64; 4]),
    /// Anno 117: width, height and the speed of its sway.
    more: Option<[f64; 3]>,
}

/// The number that the instruction whose gap is at *gap* names by its distance from the next one, or one behind it.
pub(crate) fn there(
    program: &Program,
    start: u64,
    code: &[u8],
    gap: usize,
    index: u64,
) -> Option<f64> {
    let far = i32::from_le_bytes(code[gap..gap + 4].try_into().ok()?);
    let place = (start + gap as u64 + 4).checked_add_signed(far.into())? + 4 * index;
    program.exactly(place).map(|raw| f64::from(f32::from_le_bytes(raw)))
}

/// What a key of ColorGraph has before its fields are read. None: NOT FOUND in the exe.
fn first_key(program: &Program, is_117: bool) -> Option<(f64, [f64; 4])> {
    let (address, pattern) = if is_117 { KEY_117 } else { KEY_1800 };
    let (start, code) = program.located(address, pattern)?;
    let gaps = gaps(pattern);
    let first = |index| there(program, start, &code, gaps[0], index);
    let strength = if is_117 {
        there(program, start, &code, gaps[1], 0)?
    } else {
        f32::from_le_bytes(code[gaps[1]..gaps[1] + 4].try_into().ok()?).into()
    };
    Some((first(0)?, [first(1)?, first(2)?, first(3)?, strength]))
}

/// Where the runs of ?? in *pattern* begin.
pub(crate) fn gaps(pattern: &str) -> Vec<usize> {
    let bytes: Vec<&str> = pattern.split_whitespace().collect();
    (0..bytes.len()).filter(|&at| bytes[at] == "??" && (at == 0 || bytes[at - 1] != "??")).collect()
}

impl Unsaid {
    /// None: NOT FOUND in the exe.
    pub(crate) fn read(game: &Game) -> Option<Self> {
        let program = Program::open(&game.exe()).ok()?;
        let is_117 = game.which == Which::Anno117;
        let (address, pattern) = if is_117 { MADE_117 } else { MADE_1800 };
        let (start, code) = program.located(address, pattern)?;
        let gaps = gaps(pattern);
        let four = |gap: usize| code[gaps[gap]..gaps[gap] + 4].try_into().ok();
        let number = |gap| Some(f64::from(f32::from_le_bytes(four(gap)?)));
        let there = |gap: usize, index| there(&program, start, &code, gaps[gap], index);
        let key = first_key(&program, is_117)?;
        let color = [there(0, 0)?, there(0, 1)?, there(0, 2)?, there(0, 3)?];
        Some(if is_117 {
            Self {
                color,
                key,
                range: number(2)?,
                falloff: number(3)?,
                inner: there(1, 0)?,
                outer: there(5, 0)?,
                graph_seconds: number(7)?,
                lights_surfaces: code[gaps[11] + 1] != 0, // four switches in one; this is the second
                more: Some([number(8)?, number(9)?, number(10)?]),
            }
        } else {
            Self {
                color,
                key,
                range: number(1)?,
                falloff: number(3)?,
                inner: there(2, 0)?,
                outer: there(5, 0)?,
                graph_seconds: number(8)?,
                lights_surfaces: code[gaps[11]] != 0,
                more: None,
            }
        })
    }
}

/// Only in Anno 117.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct More {
    /// Width and height of one that shines with an area.
    pub size: [f64; 2],
    /// How far it sways along x, y and z, and how fast.
    pub sway: [f64; 3],
    pub sway_speed: f64,
    pub has_no_fog: bool,
    pub has_two_sides: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Lamp {
    pub name: String,
    /// The file that has it, and its number among the LIGHT entries there.
    pub cfg: String,
    pub entry: usize,
    /// Type: 0 shines to all sides, 2 is a spot.
    pub kind: u32,
    /// Diffuse, with its strength as the last.
    pub color: [f64; 4],
    /// What a COLOR_TRANSFORM that rests multiplies that by; one that changes is in `gates`.
    pub tint: [f64; 4],
    pub range: f64,
    pub falloff: f64,
    /// Theta and Phi of a spot, in radians.
    pub cone: [f64; 2],
    pub casts_shadows: bool,
    /// ClusteredShading. Without it no surface gets its light.
    pub lights_surfaces: bool,
    /// The light that is seen in the air: how strong, how far off, and its picture.
    pub volume: f64,
    pub base_offset: f64,
    pub volume_picture: Option<String>,
    pub has_flare: bool,
    /// The colours that it goes through: when, and red, green, blue and strength; and in how many seconds.
    pub graph: Vec<(f64, [f64; 4])>,
    pub graph_seconds: f64,
    pub more: Option<More>,
    /// Where it stands, as for `parts::Part::place`; a spot shines along its own -y.
    pub place: Place,
    pub hung: Vec<Hung>,
    /// What the files that hold it wait for, and it itself (the last). All have to let it through.
    pub gates: Vec<Gate>,
    /// What moves it by itself, as for `parts::Part::turns`.
    pub turns: Vec<Turn>,
}

/// What an entry says; where it stands and what is above it comes from the walk. None: it leaves out something for which
/// the value of the exe was NOT FOUND.
/// *shade*: the colour of what holds it, which a lamp takes too (Anno1800.exe 0x141ca2216; Anno117.exe 0x14232ec09).
pub(crate) fn read(
    entry: &Node,
    shade: Option<[f64; 4]>,
    state: Option<&State>,
    unsaid: Option<&Unsaid>,
) -> Option<Lamp> {
    let said_of = |node: &Node, name: &str, without: Option<f64>| node.number(name).or(without);
    let said = |name: &str, without| said_of(entry, name, without);
    let is_on = |name: &str| entry.number(name).unwrap_or(0.0) != 0.0;
    let mut color = [0.0; 4];
    for (axis, name) in ["diffuse.r", "diffuse.g", "diffuse.b", "diffuse.a"].into_iter().enumerate()
    {
        color[axis] = said(name, unsaid.map(|own| own.color[axis]))?;
    }
    let gate = Gate::of(entry, state, shade.is_some());
    let tint = shaded(shade, entry, state, false).unwrap_or([1.0; 4]);
    // A key says only what differs from its first values (0x141cf7f60 of Anno 1800, 0x14233ad10 of Anno 117).
    let mut graph = Vec::new();
    for key in entry.child("colorgraph").iter().flat_map(|own| &own.children) {
        if key.name != "i" {
            continue;
        }
        let mut color = [0.0; 4];
        for (axis, name) in ["c.r", "c.g", "c.b", "c.a"].into_iter().enumerate() {
            color[axis] = said_of(key, name, unsaid.map(|own| own.key.1[axis]))?;
        }
        graph.push((said_of(key, "t", unsaid.map(|own| own.key.0))?, color));
    }
    let picture =
        Some(entry.value("lighttexture")).filter(|own| is_on("texturevolume") && !own.is_empty());
    let more = match unsaid.map(|own| own.more) {
        Some(Some([width, height, speed])) => Some(More {
            size: [said("width", Some(width))?, said("height", Some(height))?],
            sway: ["x", "y", "z"].map(|axis| {
                entry.child("animateoffset").and_then(|own| own.number(axis)).unwrap_or(0.0)
            }),
            sway_speed: said("animatespeed", Some(speed))?,
            has_no_fog: is_on("nofog"),
            has_two_sides: is_on("doublesided"),
        }),
        _ => None,
    };
    Some(Lamp {
        name: entry.value("name").into(),
        cfg: String::new(),
        entry: 0,
        kind: entry.bits("type"),
        color,
        tint,
        range: said("range", unsaid.map(|own| own.range))?,
        falloff: said("falloff", unsaid.map(|own| own.falloff))?,
        cone: [
            said("theta", unsaid.map(|own| own.inner))?,
            said("phi", unsaid.map(|own| own.outer))?,
        ],
        casts_shadows: is_on("castshadows"),
        lights_surfaces: entry
            .number("clusteredshading")
            .map(|own| own != 0.0)
            .or(unsaid.map(|own| own.lights_surfaces))?,
        volume: entry.number("volume").unwrap_or(0.0),
        base_offset: entry.number("baseoffset").unwrap_or(0.0),
        volume_picture: picture.map(str::to_owned),
        has_flare: is_on("lensflare"),
        graph,
        graph_seconds: said("graphduration", unsaid.map(|own| own.graph_seconds))?,
        more,
        place: Place::default(),
        hung: Vec::new(),
        gates: gate.into_iter().collect(),
        turns: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const UNSAID: Unsaid = Unsaid {
        color: [1.0; 4],
        range: 1.0,
        falloff: 2.0,
        inner: 0.5,
        outer: 0.8,
        graph_seconds: 1.0,
        lights_surfaces: true,
        key: (0.0, [1.0; 4]),
        more: None,
    };

    #[test]
    fn what_a_file_leaves_out_comes_from_the_exe() {
        let text = "<Config><ConfigType>LIGHT</ConfigType><Name>lamp</Name><Diffuse.r>0.5</Diffuse.r>\
            <Range>3</Range><ClusteredShading>0</ClusteredShading><ColorGraph><i><t>0.5</t><c.r>1</c.r>\
            <c.g>2</c.g><c.b>3</c.b><c.a>4</c.a></i><i><c.g>0.5</c.g></i></ColorGraph></Config>";
        let root = Node::read(text);
        let entry = if root.value("name").is_empty() { &root.children[0] } else { &root };
        let own = read(entry, None, None, Some(&UNSAID)).unwrap();
        assert_eq!((own.color, own.range, own.falloff), ([0.5, 1.0, 1.0, 1.0], 3.0, 2.0));
        assert!(!own.lights_surfaces && own.more.is_none());
        assert_eq!(own.graph, [(0.5, [1.0, 2.0, 3.0, 4.0]), (0.0, [1.0, 0.5, 1.0, 1.0])]);
        assert!(read(entry, None, None, None).is_none());
    }

    #[test]
    fn each_gap_of_a_pattern_is_found_once() {
        assert_eq!(gaps("c7 ?? ?? e8 ??"), [1, 4]);
        assert_eq!((gaps(MADE_1800.1).len(), gaps(MADE_117.1).len()), (12, 12));
        assert_eq!((gaps(KEY_1800.1).len(), gaps(KEY_117.1).len()), (2, 2));
    }
}
