//! The quality settings of a game: its presets, how far each setting goes, what the levels of the view distance mean,
//! and what the player chose. Each game has its rules in a file of its own.
//!
//! What a level of the other settings means is in the code of the games and not read here.
mod rules_117;
mod rules_1800;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::cfg::Node;
use crate::game::{Game, Which};
use crate::json::Json;
use crate::program::Program;
use crate::shadow::find;

/// The setting of the street life. It is no level like the others and has no largest one in the exe.
const STREET_LIFE: &str = "FeedbackQualityLevel";
const VIEW_DISTANCE: &str = "ViewDistance";

/// The levels that count in this program, by the names of the settings, for Anno 1800 and Anno 117.
static TAKEN: Mutex<[Vec<(String, usize)>; 2]> = Mutex::new([const { Vec::new() }; 2]);

/// Take these levels from now on, for what is read after this.
pub fn takes(which: Which, levels: Vec<(String, usize)>) {
    TAKEN.lock().unwrap_or_else(|own| own.into_inner())[usize::from(which == Which::Anno117)] =
        levels;
}

/// All levels that count now: what was read with others is not what would be read today.
pub fn taken(which: Which) -> Vec<(String, usize)> {
    let all = TAKEN.lock().unwrap_or_else(|own| own.into_inner());
    all[usize::from(which == Which::Anno117)].clone()
}

/// The level that was taken for the setting *name*. None: the best.
pub fn level(which: Which, name: &str) -> Option<usize> {
    let all = TAKEN.lock().unwrap_or_else(|own| own.into_inner());
    all[usize::from(which == Which::Anno117)].iter().find(|own| own.0 == name).map(|own| own.1)
}

/// Whether the level of Shader of Anno 1800 is below what the *words* of a shader ask for with
/// `#if (SHADER_QUALITY >= 1)`. None: they ask for none.
pub(crate) fn shader_is_below(words: &[String]) -> Option<bool> {
    let wanted = *find(words, "SHADER_QUALITY > = #")?.first()?;
    Some(level(Which::Anno1800, "Shader").is_some_and(|own| (own as f64) < wanted))
}

/// A setting with levels from 0 on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Setting {
    pub name: String,
    pub largest: u8,
    /// Whether the levels in engine.ini have it. VSYNC of Anno 117 has a switch of its own.
    pub is_own: bool,
}

/// One level for each of `Quality::settings`, in their order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Levels {
    pub all: Vec<u8>,
    /// FeedbackQualityLevel: how many people are out.
    pub street_life: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preset {
    pub name: String,
    pub levels: Levels,
}

/// What a level of ViewDistance means.
#[derive(Clone, Debug, PartialEq)]
pub struct Distances {
    pub view: f64,
    pub objects: f64,
    pub clusters_from: f64,
    pub clusters_to: f64,
    pub terrain_cache: f64,
    pub cluster_cache: f64,
    /// Smaller things are not drawn, in pixels.
    pub smallest: f64,
    pub fade: f64,
    /// The size on the screen is multiplied by it before a level of detail is chosen. Anno 1800 has none.
    pub detail_bias: Option<f64>,
    pub details: [f64; 5],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Reach {
    /// By the level of ViewDistance.
    pub levels: Vec<Distances>,
    /// Anno 1800 has neither of these.
    pub detail_areas: Option<[f64; 5]>,
    pub least_details: Option<[f64; 5]>,
}

#[derive(Clone, Debug)]
pub struct Quality {
    pub which: Which,
    pub settings: Vec<Setting>,
    /// The last one is the player's own; it has these levels until they are changed.
    pub presets: Vec<Preset>,
    /// Which preset a new game has.
    pub usual: Option<usize>,
    pub reach: Option<Reach>,
    /// The same with ExtendedCameraDistance.
    pub far_reach: Option<Reach>,
    /// Where the game keeps its settings below the player's documents.
    pub file: Option<PathBuf>,
    pub not_found: Vec<String>,
}

/// What the player chose in the game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    /// A number in `Quality::presets`.
    pub preset: usize,
    pub levels: Levels,
    pub is_camera_extended: bool,
}

/// The folder of a game below the documents, as its exe names it.
pub(crate) fn below_documents(which: Which, program: &Program) -> Option<PathBuf> {
    match which {
        Which::Anno1800 => rules_1800::folder(program).map(PathBuf::from),
        // The first part of the path to its settings.
        Which::Anno117 => rules_117::file(program)?.iter().next().map(PathBuf::from),
    }
}

/// Anno 1800: its folder below the documents.
pub(crate) fn folder_1800(program: &Program) -> Option<String> {
    rules_1800::folder(program)
}

/// What the address of *code* [end - 4 .. end] leads to, where the next instruction is at *end*.
pub(crate) fn target(at: u64, code: &[u8], end: usize) -> Option<u64> {
    let away = i32::from_le_bytes(code.get(end.checked_sub(4)?..end)?.try_into().ok()?);
    (at + end as u64).checked_add_signed(away.into())
}

fn names(program: &Program, table: u64, count: usize) -> Option<Vec<String>> {
    let one = |index| program.text(u64::from_le_bytes(program.exactly(table + 8 * index as u64)?));
    (0..count).map(one).collect()
}

fn five(node: &Node, name: &str) -> Option<[f64; 5]> {
    let own = node.child(name)?;
    let mut found = [0.0; 5];
    for (index, one) in found.iter_mut().enumerate() {
        *one = own.number(&format!("lod{index}"))?;
    }
    Some(found)
}

impl Reach {
    /// The distances of the level that was taken (`takes`), else those of the best.
    pub fn now(&self, which: Which) -> Option<&Distances> {
        level(which, VIEW_DISTANCE).and_then(|own| self.levels.get(own)).or(self.levels.last())
    }

    /// Of the usual camera of the *game*, without the rest of its quality.
    pub fn of(game: &Game) -> Option<Self> {
        let name = match game.which {
            Which::Anno1800 => rules_1800::DEFAULT,
            Which::Anno117 => rules_117::DEFAULT,
        };
        Self::read(&String::from_utf8_lossy(&game.bytes(name).ok()?), game.which)
    }

    /// The words of the readers 0x1422f72d0 of Anno 117 and 0x141c72190 of Anno 1800.
    fn read(text: &str, which: Which) -> Option<Self> {
        let is_117 = which == Which::Anno117;
        let fade = if is_117 { rules_117::FADE } else { rules_1800::FADE };
        let root = Node::read(text);
        let own = root.find("viewdistance")?;
        let levels =
            (0..).map_while(|level| own.child(&format!("qualitylevel{level}"))).map(|one| {
                let number = |name| one.number(name);
                Some(Distances {
                    view: number("viewdistance")?,
                    objects: number("objectviewdistance")?,
                    clusters_from: number("clusterstartdistance")?,
                    clusters_to: number("clusterviewdistance")?,
                    terrain_cache: number("terraincachesizefactor")?,
                    cluster_cache: number("dclustercachesizefactor")?,
                    smallest: number("minimumobjectsizeinpixels")?,
                    fade: number(fade)?,
                    detail_bias: if is_117 { Some(number("lodbias")?) } else { None },
                    details: five(one, "loddistances")?,
                })
            });
        let levels: Vec<Distances> = levels.collect::<Option<_>>()?;
        let (detail_areas, least_details) = match which {
            Which::Anno117 => (Some(five(own, "lodareas")?), Some(five(own, "lodmindistances")?)),
            Which::Anno1800 => (None, None),
        };
        (!levels.is_empty()).then_some(Self { levels, detail_areas, least_details })
    }
}

impl Quality {
    pub fn read(game: &Game) -> Self {
        let mut own = Self {
            which: game.which,
            settings: Vec::new(),
            presets: Vec::new(),
            usual: None,
            reach: None,
            far_reach: None,
            file: None,
            not_found: Vec::new(),
        };
        match Program::open(&game.exe()) {
            Ok(program) => own.of_program(&program),
            Err(problem) => own.not_found.push(problem),
        }
        let (near, far) = match game.which {
            Which::Anno1800 => (rules_1800::DEFAULT, rules_1800::EXTENDED),
            Which::Anno117 => (rules_117::DEFAULT, rules_117::EXTENDED),
        };
        let reach =
            |name| Reach::read(&String::from_utf8_lossy(&game.bytes(name).ok()?), game.which);
        (own.reach, own.far_reach) = (reach(near), reach(far));
        for (name, reach) in [(near, &own.reach), (far, &own.far_reach)] {
            if reach.is_none() {
                own.not_found.push(name.into());
            }
        }
        own
    }

    fn of_program(&mut self, program: &Program) {
        let (settings, file) = match self.which {
            Which::Anno1800 => (rules_1800::settings(program), rules_1800::file(program)),
            Which::Anno117 => (rules_117::settings(program), rules_117::file(program)),
        };
        self.settings = settings.unwrap_or_default();
        self.file = file;
        let count = self.settings.len();
        let (presets, names) = match self.which {
            Which::Anno1800 => {
                (rules_1800::presets(program, count), rules_1800::preset_names(program))
            }
            Which::Anno117 => {
                (rules_117::presets(program, count), rules_117::preset_names(program))
            }
        };
        let found = presets.zip(names);
        if let Some(((levels, usual), names)) =
            found.filter(|((levels, _), names)| levels.len() == names.len())
        {
            self.presets = names
                .into_iter()
                .zip(levels)
                .map(|(name, levels)| Preset { name, levels })
                .collect();
            self.usual = Some(usual).filter(|&usual| usual < self.presets.len());
        }
        for (what, is_there) in [
            ("the quality settings and their largest levels", !self.settings.is_empty()),
            ("the quality presets", !self.presets.is_empty()),
            ("the quality of a new game", self.usual.is_some()),
            ("the place of engine.ini", self.file.is_some()),
        ] {
            if !is_there {
                self.not_found.push(what.into());
            }
        }
    }

    /// What *levels* say about the distances.
    pub fn distances(&self, levels: &Levels, is_camera_extended: bool) -> Option<&Distances> {
        let place = self.settings.iter().position(|one| one.name == VIEW_DISTANCE)?;
        let reach = if is_camera_extended { &self.far_reach } else { &self.reach };
        reach.as_ref()?.levels.get(usize::from(*levels.all.get(place)?))
    }

    /// What the player chose, from the settings of the game below their *documents*. It is only read. None: the game has
    /// not saved any, or the file is damaged.
    pub fn chosen(&self, documents: &Path) -> Option<Choice> {
        self.choice(&self.saved(documents)?)
    }

    /// All that the game keeps in its settings.
    pub fn saved(&self, documents: &Path) -> Option<Json> {
        let text = fs::read_to_string(documents.join(self.file.as_ref()?)).ok()?;
        Json::read(&text)
    }

    /// What the player chose, by that *file*.
    pub fn choice(&self, file: &Json) -> Option<Choice> {
        let engine = file.get("RenderEngine")?;
        let named = engine.get("QualitySetting").and_then(Json::text);
        let preset = named
            .and_then(|name| self.presets.iter().position(|one| one.name == name))
            .or(self.usual)?;
        let mut levels = self.presets[preset].levels.clone();
        // Anno 1800 reads the levels of every preset (0x140a6f930), Anno 117 only those of the last one.
        let is_read = self.which == Which::Anno1800 || preset + 1 == self.presets.len();
        if let Some(own) = engine.get(&self.presets[preset].name).filter(|_| is_read) {
            for (level, setting) in
                levels.all.iter_mut().zip(&self.settings).filter(|(_, setting)| setting.is_own)
            {
                if let Some(number) = own.get(&setting.name).and_then(Json::number) {
                    *level = (number as u8).min(setting.largest);
                }
            }
            if let Some(number) = own.get(STREET_LIFE).and_then(Json::number) {
                levels.street_life = number as u32;
            }
        }
        let camera = match self.which {
            Which::Anno1800 => rules_1800::CAMERA,
            Which::Anno117 => rules_117::CAMERA,
        };
        let is_camera_extended =
            file.get(camera).and_then(|own| own.get("ExtendedCameraDistance")).and_then(Json::is);
        let is_camera_extended = is_camera_extended.unwrap_or(false);
        Some(Choice { preset, levels, is_camera_extended })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_game_has_its_own_way_to_read_the_file() {
        let setting = |name: &str, is_own| Setting { name: name.into(), largest: 3, is_own };
        let preset = |name: &str, level| Preset {
            name: name.into(),
            levels: Levels { all: vec![level; 2], street_life: 1 },
        };
        let mut own = Quality {
            which: Which::Anno117,
            settings: vec![setting("Water", true), setting("VSYNC", false)],
            presets: vec![preset("Low", 0), preset("Custom", 2)],
            usual: Some(0),
            reach: None,
            far_reach: None,
            file: None,
            not_found: Vec::new(),
        };
        let choice = |own: &Quality, quality: &str| {
            let levels = "{\"Water\": 9, \"VSYNC\": 0}";
            let text = format!(
                "{{\"RenderEngine\": {{{quality}\"Low\": {levels}, \"Custom\": {levels}}}}}"
            );
            let found = own.choice(&Json::read(&text).unwrap()).unwrap();
            (found.preset, found.levels.all)
        };
        assert_eq!(choice(&own, "\"QualitySetting\": \"Custom\", "), (1, vec![3, 2]));
        assert_eq!(choice(&own, "\"QualitySetting\": \"Low\", "), (0, vec![0, 0]));
        assert_eq!(choice(&own, ""), (0, vec![0, 0]));
        own.which = Which::Anno1800;
        assert_eq!(choice(&own, ""), (0, vec![3, 0]));
    }
}
