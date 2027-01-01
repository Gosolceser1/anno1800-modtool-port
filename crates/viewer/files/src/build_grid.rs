//! The grid that a game lays on the ground while one builds: the technique BuildGrid of its shaders/fx/misc.fx. Here are
//! its colours, widths and size; anno_render draws it.
//!
//! Anno 1800: ColorConfig (asset 140577) > BuildColors is read at 0x14208db60; the names of its modes stand in a table at
//! 0x1452beb10 and those of its tiles at 0x1452beb80, so the number of a mode or tile is its place in that list. The
//! controller 0x140b264b0 sends the grid, 0x140b24a20 picks the mode, 0x140b251c0 works out the radius around a building,
//! 0x140b24320 takes the widths and the colour of the border, 0x141ed29d0 fills the buffer of the shader (cbMiscBuildGrids).
//! Anno 117: the same tags for each region are read at 0x142a9e6d0, the controller is 0x1434f70d0, the radius
//! 0x1434f48e0, the buffer 0x1426200f0.
//!
//! What the player's settings change is as in a new game: no gamepad (Anno 1800), no colours for the colour-blind (Anno 117).
use std::collections::HashMap;

use crate::cfg::Node;
use crate::game::{Game, Which};
use crate::operands::{loads, written};
use crate::plans::memmem;
use crate::program::Program;

/// What a grid lies around; the radius in tiles, as the asset says it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Around {
    /// A building: mode `Default` of Anno 1800.
    Building,
    /// One with the ground that it works on: `FreeAreaProductivity`.
    Area(f64),
    /// The owner of a module that is being placed, as far as its modules may stand: `Module_Radius`.
    Owner(f64),
}

/// How a grid looks in one of its modes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Mode {
    /// `BuildingRadiusLinesColor` and `BuildingRadiusLinesThickness`: the edge of the grid.
    border: u32,
    thick: f64,
    /// `BuildingRadiusSizeModifier`: so many tiles past the building. Below 0: the usual radius.
    more: f64,
    /// `FadeOutBorder`.
    fades: bool,
    /// `GridlineThickness`.
    line: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Colors {
    /// Of the tile `Default`: 0xAARRGGBB.
    fill: u32,
    line: u32,
    /// In the order of `Around`.
    modes: [Mode; 3],
}

/// What the settings of the game say.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Said {
    /// By the region in Anno 117; Anno 1800 has one for all, without a name.
    colors: HashMap<String, Colors>,
}

/// The names of a `Node` are in lower case.
fn color(node: Option<&Node>, tag: &str) -> Option<u32> {
    node?.value(tag).parse::<i64>().ok().map(|own| own as u32)
}

/// Anno 1800: one of the `GridDiplayModes`; what it does not say is in *usual*.
fn mode(own: Option<&Node>, usual: &Node) -> Option<Mode> {
    let from = |tag: &str| own.and_then(|own| own.number(tag)).or_else(|| usual.number(tag));
    let border = color(own, "buildingradiuslinescolor")
        .or_else(|| color(Some(usual), "buildingradiuslinescolor"));
    Some(Mode {
        border: border?,
        thick: from("buildingradiuslinesthickness")?,
        more: from("buildingradiussizemodifier")?,
        fades: from("fadeoutborder")? != 0.0,
        line: from("gridlinethickness")?,
    })
}

fn of_1800(own: &Node, usual: &Node) -> Option<Colors> {
    let tile = own.child("gridtiledescription")?.child("default")?;
    let modes = own.child("griddiplaymodes")?;
    let one = |name: &str| mode(modes.child(name), usual);
    Some(Colors {
        fill: color(Some(tile), "fillcolor")?,
        line: color(Some(tile), "linecolor")?,
        modes: [one("default")?, one("freeareaproductivity")?, one("module_radius")?],
    })
}

/// A region of Anno 117.
fn of_117(own: &Node) -> Option<Colors> {
    let tile = own.child("gridtiledescription")?.child("default")?;
    // One colour for each kind of sight; a new game has `None`.
    let color = |own: &Node, tag: &str| color(own.child(tag), "none");
    let line = own.number("borderthickness")?;
    // 0x1434f7984: that is the width of a line, and twice as much that of the edge; 0x1434f5057: every building has the
    // same number of tiles around it, which is in the exe.
    let mode = Mode {
        border: color(own, "bordercolor")?,
        thick: line + line,
        more: 0.0,
        fades: true,
        line,
    };
    Some(Colors {
        fill: color(tile, "fillcolor")?,
        line: color(tile, "linecolor")?,
        modes: [mode; 3],
    })
}

impl Said {
    /// From the texts of assets.xml and properties.xml. What is not said there is missing, and `Rules::grid` tells it.
    pub fn read(which: Which, assets: &[u8], properties: &str) -> Self {
        let block = |text: &[u8], tag: &str| {
            let (start, end) = (format!("<{tag}>"), format!("</{tag}>"));
            let at = memmem(text, start.as_bytes())?;
            let until = at + memmem(&text[at..], end.as_bytes())? + end.len();
            Some(Node::read(&String::from_utf8_lossy(&text[at..until])))
        };
        let whole = block(assets, "BuildColors");
        let own = whole.as_ref().and_then(|own| own.child("buildcolors").or(Some(own)));
        let colors = match which {
            Which::Anno1800 => {
                let usual = block(properties.as_bytes(), "GridDiplayModes");
                let usual = usual.as_ref().map(|own| own.child("griddiplaymodes").unwrap_or(own));
                let found = own.zip(usual).and_then(|(own, usual)| of_1800(own, usual));
                found.map(|own| (String::new(), own)).into_iter().collect()
            }
            Which::Anno117 => {
                let regions = own.iter().flat_map(|own| &own.children);
                regions.filter_map(|own| Some((own.name.clone(), of_117(own)?))).collect()
            }
        };
        Self { colors }
    }
}

/// The numbers in the exe.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rules {
    which: Which,
    /// A colour of the settings is raised to it to be light.
    power: f64,
    /// A width of 1 is the height of the picture divided by that.
    height: f64,
    /// The largest radius in tiles, and that around what has no ground of its own.
    most: f64,
    usual: f64,
    /// Anno 117: so many tiles past the building.
    more: f64,
    /// The grid fades from that part of its radius on.
    half: f64,
    /// So many tiles before its radius it is gone.
    before: f64,
}

/// Where a number is: its address, the code there, and where its four bytes end or begin.
type At = (u64, &'static str, usize);

/// Anno 1800, in the order of `Rules::read`.
const OF_1800: [At; 5] = [
    (0x1_41ED_2B22, "f3440f100d????????33f6488bbd78010000", 9),
    (0x1_41ED_2D10, "f3440f1015????????0f1f8000000000", 9),
    (0x1_40B2_525B, "f30f1005????????0f287424204883c438c3", 8),
    (0x1_40B2_717E, "f30f1005????????837de801", 8),
    (0x1_40B2_7074, "f30f103d????????49394500", 8),
];
const OF_117: [At; 5] = [
    (0x1_4262_026A, "c57a100d????????498bbc2400020000", 8),
    (0x1_4262_04AC, "c57a1015????????488b5c2450", 8),
    (0x1_434F_4C94, "c5fa1035????????664183bd8004000006", 8),
    (0x1_434F_7AAF, "c57a100d????????4885d2", 8),
    (0x1_434F_7844, "c57a1015????????c57a101d????????807d0000", 8),
];
/// mov eax,20: the largest radius.
const MOST_1800: At = (0x1_40B2_5233, "b8????????3bc80f4fc8660f6ec1", 1);
/// add eax,10; mov ecx,20.
const PAST_117: At = (0x1_434F_5057, "83c0??b9????????3bc10f4fc1c5f857c0", 2);

/// A grid of the game around one building, as the shader gets it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    /// Light, red, green, blue, and how much each covers: a tile, its lines and the edge of the grid.
    pub fill: [f32; 4],
    pub line: [f32; 4],
    pub border: [f32; 4],
    /// Half the width of the edge and the whole width of a line, in parts of half the height of the picture.
    pub thick: f64,
    pub thin: f64,
    /// Tiles whose middle is at most so far from the middle of the building.
    pub radius: f64,
    /// Where it begins to fade and where it is gone. Two times 0: it does not.
    pub fade: [f64; 2],
}

impl Rules {
    /// Err: what was NOT FOUND.
    pub fn read(game: &Game) -> Result<Self, String> {
        let program = Program::open(&game.exe())?;
        let places = match game.which {
            Which::Anno1800 => &OF_1800,
            Which::Anno117 => &OF_117,
        };
        let names = [
            "what makes a colour light",
            "the height of a picture",
            "the usual radius",
            "where it fades",
            "its end",
        ];
        let mut found = [0.0; 5];
        for ((own, &(address, code, end)), name) in found.iter_mut().zip(places).zip(names) {
            let [number] = loads(&program, address, code, [end])
                .ok_or(format!("{name}, for the build grid, in the exe"))?;
            *own = number;
        }
        let whole = |own: [u8; 4]| f64::from(i32::from_le_bytes(own));
        let (most, more) = match game.which {
            Which::Anno1800 => {
                let (address, code, at) = MOST_1800;
                (written(&program, address, code, [at]).map(|[own]| whole(own)), Some(0.0))
            }
            Which::Anno117 => {
                let (address, code, at) = PAST_117;
                let code = program.located(address, code).map(|own| own.1);
                let most = code.as_ref().and_then(|own| own.get(at + 2..at + 6)?.try_into().ok());
                (most.map(whole), code.and_then(|own| own.get(at).map(|&own| f64::from(own as i8))))
            }
        };
        let most = most.ok_or("the largest radius of a build grid in the exe")?;
        let more = more.ok_or("the tiles past a building, for the build grid, in the exe")?;
        let [power, height, usual, half, before] = found;
        if height <= 0.0 || most <= 0.0 {
            return Err("the numbers of the build grid in the exe".into());
        }
        Ok(Self { which: game.which, power, height, most, usual, more, half, before })
    }

    /// 0x141ed2b7a and 0x1426202c6: light = (part / 255) ^ 2.2 for red, green and blue; how much covers stays as it is.
    fn light(&self, own: u32) -> [f32; 4] {
        let part = |shift: u32| f64::from((own >> shift) as u8) / 255.0;
        let [red, green, blue] = [16, 8, 0].map(|shift| part(shift).powf(self.power) as f32);
        [red, green, blue, part(24) as f32]
    }

    /// *size*: how many tiles the building is wide and deep, None if its ground is not known. *region*: where it stands.
    pub fn grid(
        &self,
        said: &Said,
        region: Option<&str>,
        size: Option<[f64; 2]>,
        around: Around,
    ) -> Result<Grid, String> {
        let region = if self.which == Which::Anno117 { region.unwrap_or_default() } else { "" };
        let own = said
            .colors
            .get(&region.to_lowercase())
            .ok_or_else(|| format!("the colours of the build grid, region {region:?}"))?;
        let (mode, reach) = match around {
            Around::Building => (own.modes[0], None),
            Around::Area(own_radius) => (own.modes[1], Some(own_radius)),
            Around::Owner(own_radius) => (own.modes[2], Some(own_radius)),
        };
        // 0x140b251c0 and 0x1434f5036: min(20, max(int(width), int(depth)) + so many more)
        let past = |more: f64| {
            size.map(|[wide, deep]| (wide.trunc().max(deep.trunc()) + more.trunc()).min(self.most))
        };
        // 0x140b24ae9 and 0x140b24b33: Anno 1800 takes the radius of the area or of the owner as it is. Anno 117 keeps
        // that one apart (+0x488), and its grid (+0x484) is as large as around any building.
        let radius = match (self.which, reach) {
            (Which::Anno1800, Some(reach)) if reach > 0.0 => reach,
            (Which::Anno1800, _) if mode.more < 0.0 => self.usual,
            (Which::Anno1800, _) => past(mode.more).unwrap_or(mode.more),
            (Which::Anno117, _) => past(self.more).unwrap_or(self.usual),
        };
        let radius = if radius > 0.0 { radius } else { self.usual };
        // 0x140b271ab: it begins at half the radius and ends a tile before it. 0x1434f8685: the grid itself is a tile
        // smaller than its radius, and all is counted from that.
        let (radius, end) = match self.which {
            Which::Anno1800 => (radius, radius - self.before),
            Which::Anno117 => (radius - self.before, radius - self.before),
        };
        Ok(Grid {
            fill: self.light(own.fill),
            line: self.light(own.line),
            border: self.light(mode.border),
            thick: mode.thick / self.height,
            thin: mode.line / self.height,
            radius,
            fade: if mode.fades { [radius * self.half, end] } else { [0.0; 2] },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ASSETS_1800: &[u8] = b"<a><BuildColors><GridTileDescription><Default><FillColor>16777215</FillColor>\
        <LineColor>-8355712</LineColor></Default></GridTileDescription><GridDiplayModes><FreeAreaProductivity>\
        <FadeOutBorder>0</FadeOutBorder></FreeAreaProductivity><Module_Radius><FadeOutBorder>0</FadeOutBorder></Module_Radius><Default><BuildingRadiusLinesThickness>0\
        </BuildingRadiusLinesThickness><BuildingRadiusSizeModifier>8</BuildingRadiusSizeModifier></Default>\
        </GridDiplayModes></BuildColors></a>";
    const USUAL: &str = "<b><GridDiplayModes><BuildingRadiusLinesColor>-8553091</BuildingRadiusLinesColor>\
        <BuildingRadiusLinesThickness>3</BuildingRadiusLinesThickness><BuildingRadiusSizeModifier>-1\
        </BuildingRadiusSizeModifier><FadeOutBorder>1</FadeOutBorder><GridlineThickness>1</GridlineThickness>\
        </GridDiplayModes></b>";
    const ASSETS_117: &[u8] = b"<a><BuildColors><Roman><BorderThickness>0.5</BorderThickness><BorderColor><None>-1</None>\
        </BorderColor><GridTileDescription><Default><FillColor><None>1</None></FillColor><LineColor><Protanopia>9</Protanopia>\
        <None>-2101691718</None></LineColor></Default></GridTileDescription></Roman><Other/></BuildColors></a>";

    fn rules(which: Which) -> Rules {
        let more = if which == Which::Anno117 { 10.0 } else { 0.0 };
        Rules {
            which,
            power: 2.2,
            height: 1080.0,
            most: 20.0,
            usual: 10.0,
            more,
            half: 0.5,
            before: 1.0,
        }
    }

    #[test]
    fn a_grid_of_anno_1800_goes_past_the_building() {
        let said = Said::read(Which::Anno1800, ASSETS_1800, USUAL);
        let own = rules(Which::Anno1800);
        let grid = |size, around| own.grid(&said, Some("Moderate"), size, around).unwrap();
        let house = grid(Some([3.0, 4.9]), Around::Building);
        assert_eq!((house.radius, house.fade, house.thick), (12.0, [6.0, 11.0], 0.0));
        assert_eq!((house.fill[3], house.line[3], house.thin), (0.0, 1.0, 1.0 / 1080.0));
        assert!((house.line[0] - 0.2195).abs() < 1e-3);
        assert_eq!(
            (grid(Some([30.0, 4.0]), Around::Building).radius, grid(None, Around::Building).radius),
            (20.0, 8.0)
        );
        for around in [Around::Area(27.0), Around::Owner(27.0)] {
            let own = grid(Some([3.0, 4.0]), around);
            assert_eq!((own.radius, own.fade, own.thick), (27.0, [0.0; 2], 3.0 / 1080.0));
        }
    }

    #[test]
    fn a_grid_of_anno_117_is_that_of_its_region() {
        let said = Said::read(Which::Anno117, ASSETS_117, "");
        let own = rules(Which::Anno117);
        assert_eq!(said.colors.len(), 1);
        let missing = |region| own.grid(&said, region, None, Around::Building).is_err();
        assert!(missing(Some("Celtic")) && missing(None));
        let house = own.grid(&said, Some("Roman"), Some([3.0, 4.0]), Around::Building).unwrap();
        assert_eq!(
            own.grid(&said, Some("Roman"), Some([3.0, 4.0]), Around::Area(7.0)).unwrap(),
            house
        );
        assert_eq!((house.radius, house.fade), (13.0, [6.5, 13.0]));
        assert_eq!((house.thin, house.thick), (0.5 / 1080.0, 1.0 / 1080.0));
        assert_eq!(own.grid(&said, Some("Roman"), None, Around::Building).unwrap().radius, 9.0);
    }

    /// `ANNO_GAMES`: folders with a game, `;` between them.
    #[test]
    #[ignore = "needs the games"]
    fn the_numbers_of_the_games() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(std::path::Path::new(folder)).unwrap();
            let own = Rules::read(&game).unwrap();
            assert!((own.power - 2.2).abs() < 1e-6);
            assert_eq!(Rules { power: 2.2, ..own }, rules(game.which));

            // cbMiscBuildGrids around a house of 3 x 4 tiles, worked out by hand from the settings and those numbers:
            // cBuildGridStyles[3], [4], cBuildGridBorderColor, cBuildGridLineThickness, cBuildGridBorderThickness, and
            // radius, fadeStart and fadeEnd of cBuildGridInstanceData[1].
            let from = crate::catalogue::sources(game.which);
            let properties = game.bytes(from.properties).unwrap();
            let assets = game.together(from.assets).unwrap();
            let said = Said::read(game.which, &assets, &String::from_utf8_lossy(&properties));
            let light = |parts: [u8; 4]| {
                let [red, green, blue, covers] = parts.map(|own| f64::from(own) / 255.0);
                [red.powf(2.2), green.powf(2.2), blue.powf(2.2), covers]
            };
            type Wanted = (&'static str, [[u8; 4]; 3], [f64; 5]);
            let wanted: Vec<Wanted> = match game.which {
                // 16777215, -8355712, -8553091
                Which::Anno1800 => vec![(
                    "",
                    [[255, 255, 255, 0], [128, 128, 128, 255], [125, 125, 125, 255]],
                    [1.0 / 1080.0, 0.0, 12.0, 6.0, 11.0],
                )],
                // 1011508051, -2101691718, -856953877
                Which::Anno117 => vec![(
                    "Roman",
                    [[0x4a, 0x63, 0x53, 0x3c], [0xba, 0xba, 0xba, 0x82], [0xeb, 0xeb, 0xeb, 0xcc]],
                    [0.5 / 1080.0, 1.0 / 1080.0, 13.0, 6.5, 13.0],
                )],
            };
            println!("{:?}: {:x?}", game.which, said);
            for (region, colors, numbers) in wanted {
                let own =
                    own.grid(&said, Some(region), Some([3.0, 4.0]), Around::Building).unwrap();
                println!("{own:?}");
                for (own, wanted) in [own.fill, own.line, own.border].into_iter().zip(colors) {
                    let far = own
                        .into_iter()
                        .zip(light(wanted))
                        .map(|(own, wanted)| (f64::from(own) - wanted).abs());
                    assert!(far.into_iter().all(|own| own < 1e-6), "{wanted:?}");
                }
                assert_eq!([own.thin, own.thick, own.radius, own.fade[0], own.fade[1]], numbers);
            }
        }
    }
}
