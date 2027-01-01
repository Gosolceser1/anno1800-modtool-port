//! The particle effects that a .cfg starts: which file, where, how it looks, and when it runs.
//!
//! The twin of app/particle_playback.py (`particle_entry_fields`, `plan_run`, `effect_time`) and of `records` in
//! app/burn_fire.py, which name the code of the games. `parts::parts` finds them with everything else of an object;
//! `fires` reads the file of an effect alone. app/particle_playback.py `hang_on_joints` is `Hung`, as for any part.
use crate::cfg::{Node, Place, resolved};
use crate::effect_afar::Said;
pub use crate::effect_run::Run;
use crate::effect_run::{Ends, Fades};
use crate::game::{Game, Which};
use crate::gate::{Gate, shaded};
use crate::parts::Hung;
use crate::program::Program;
use crate::sequence::{Play, Sequences, State};
use crate::turning::Turn;

/// What Anno 1800 has where an entry says nothing. All other fields stand in every shipped entry of the game that
/// knows them (5,869 of Anno 1800, 12,723 of Anno 117). None: not in this game, or NOT FOUND in its exe.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Unsaid {
    pub has_strong_depth_bias: Option<bool>,
    pub darkens_at_night: Option<bool>,
    /// The scale that an entry with a `gate::Fade` of its size (mode 2) has at least.
    pub smallest_scale: Option<f64>,
    /// Anno 117: how its effects thin out where their file does not say it.
    pub afar: Option<Afar>,
    /// What the end of its part of a sequence does to an effect.
    pub ends: Ends,
}

impl Unsaid {
    pub(crate) fn read(game: &Game) -> Self {
        let Ok(program) = Program::open(&game.exe()) else { return Self::default() };
        let fades = Fades::read(&program, game.which);
        let ends = Ends::Off { keeps_time: game.which == Which::Anno1800, fades };
        if game.which != Which::Anno1800 {
            return Self { afar: Afar::unsaid(&program), ends, ..Self::default() };
        }
        // The entry before it is read: eight switches from +0xd0 on, then two from +0xd8.
        let switches = "48 c7 83 d0 00 00 00 ?? ?? ?? ?? 66 c7 83 d8 00 00 00 ?? ??";
        let code = program.located(0x141CB5F77, switches).map(|(_, code)| code);
        // scale = max(share * share * scale, [smallest])
        let shrink = "f3 0f 59 c9 f3 0f 59 4f 1c f3 0f 5f 0d ?? ?? ?? ??";
        let smallest = program.located(0x141CCB17D, shrink).and_then(|(at, code)| {
            let step = i32::from_le_bytes(code[13..17].try_into().ok()?);
            let place = (at + code.len() as u64).checked_add_signed(step.into())?;
            program.exactly(place).map(|raw| f64::from(f32::from_le_bytes(raw)))
        });
        Self {
            // The store of four bytes is widened with its sign.
            has_strong_depth_bias: code.as_ref().map(|code| code[10] >= 0x80),
            darkens_at_night: code.as_ref().map(|code| code[19] != 0),
            smallest_scale: smallest,
            afar: None,
            ends,
        }
    }
}

/// Anno 117: from far away an effect has fewer particles, and smaller ones.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Afar {
    /// Metres from the camera to its middle: from here on, and where it is at its thinnest.
    pub near: f64,
    pub far: f64,
    /// The share of the particles that is left there, and their size.
    pub kept: f64,
    pub size: f64,
    /// Beside that its size goes from one distance to another: metres, size, metres, size.
    pub grows: [f64; 4],
}

impl Afar {
    /// What stands in the exe of Anno 117. None: NOT FOUND, and nothing is left out.
    fn unsaid(program: &Program) -> Option<Self> {
        // An entry before it is read: DistanceScale* (+0x104 to +0x110), WorstLoDDistance (+0x114) and
        // WorstLoDDensity (+0x118). The third number is scrambled with one that stands elsewhere.
        let before = "c7 83 04 01 00 00 ?? ?? ?? ?? c7 83 08 01 00 00 ?? ?? ?? ?? 8b 3d ?? ?? ?? ?? 81 f7 ?? ?? ?? ?? \
            89 bb 0c 01 00 00 c7 83 10 01 00 00 ?? ?? ?? ?? c7 83 14 01 00 00 ?? ?? ?? ?? c7 83 18 01 00 00 ?? ?? ?? ??";
        let (at, before) = program.located(0x14AB8391F, before)?;
        // What every draw call has beside the two: a switch, the near distance and the size.
        let packs = "c1 e1 08 0b c1 c1 e0 08 0d ?? ?? ?? ?? 89 47 70";
        let (_, packs) = program.located(0x1425A4DD1, packs)?;
        let four = |code: &[u8], at: usize| <[u8; 4]>::try_from(&code[at..at + 4]).ok();
        let [size, _, _, near] = four(&packs, 9)?;
        let own = |at| four(&before, at).map(|raw| f64::from(f32::from_le_bytes(raw)));
        // particle_bindless.fx UnpackBestLodDist and UnpackWorstLodScale.
        let (near, size) = (f64::from(near & 0x7F), f64::from(size) / 255.0 * 2.0);
        let place = (at + 26).checked_add_signed(i32::from_le_bytes(four(&before, 22)?).into())?;
        let hidden =
            u32::from_le_bytes(program.exactly(place)?) ^ u32::from_le_bytes(four(&before, 28)?);
        let grows = [own(6)?, own(16)?, f64::from(f32::from_bits(hidden)), own(44)?];
        Some(Self { near, far: own(54)?, kept: own(64)?, size, grows })
    }

    /// That of an entry, as it goes to the card: in a byte each.
    fn of(entry: &Node, unsaid: Self) -> Self {
        let far = entry.number("worstloddistance;").unwrap_or(unsaid.far);
        let kept = entry.number("worstloddensity;").unwrap_or(unsaid.kept);
        // Below 0 it is a large number without a sign, and that is cut to 255 too.
        let far = if far <= -1.0 { 255.0 } else { far.trunc().clamp(0.0, 255.0) };
        let kept = (kept.clamp(0.0, 1.0) * 255.0).trunc() / 255.0;
        let names = ["startdistance;", "startscale;", "enddistance;", "endscale;"];
        let grows = std::array::from_fn(|at| {
            entry.number(&format!("distancescale{}", names[at])).unwrap_or(unsaid.grows[at])
        });
        Self { far, kept, grows, ..unsaid }
    }
}

/// What a PARTICLE entry says of its look.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    /// How fast the effect runs.
    pub speed: f64,
    /// The colour that it is multiplied by.
    pub tint: [f64; 4],
    pub wind: f64,
    /// It fades where it meets something.
    pub is_soft: bool,
    pub is_early: bool,
    pub takes_shadows: bool,
    pub has_depth_bias: bool,
    /// Anno 1800. None: neither the entry nor the exe says it.
    pub has_strong_depth_bias: Option<bool>,
    pub glow: f64,
    pub ignores_exposure: bool,
    /// The particles move with what the effect hangs on; otherwise they stay where they were born.
    pub is_bound: bool,
    /// Anno 1800.
    pub darkens_at_night: Option<bool>,
    /// Columns, rows and number of the pictures on its sheet.
    pub pictures: Option<[u32; 3]>,
    /// The sheet that it shows instead of the one its .rdp names (Anno1800.exe 0x141d987f2, Anno117.exe 0x1425a3770).
    pub sheet: Option<String>,
    /// Anno 117. None: all of it is drawn from everywhere.
    pub afar: Option<Afar>,
    /// How it thins out from far away.
    pub thins: Said,
}

impl Look {
    fn of(entry: &Node, unsaid: &Unsaid) -> Self {
        let number = |name, without| entry.number(name).unwrap_or(without);
        let is_on = |name| number(name, 0.0) > 0.0;
        let said = |name| entry.number(name).map(|value| value > 0.0);
        let three = |name: &str, without| {
            let own = entry.child(name)?;
            Some(["x", "y", "z"].map(|axis| own.number(axis).unwrap_or(without)))
        };
        let [red, green, blue] = three("color", 1.0).unwrap_or([1.0; 3]);
        let speed = number("timescale", 1.0);
        Self {
            speed: if speed > 0.0 { speed } else { 1.0 },
            tint: [red, green, blue, number("alpha", 1.0)],
            wind: number("windimpact", 0.0),
            is_soft: is_on("softparticlesenabled"),
            is_early: is_on("earlypass"),
            takes_shadows: is_on("receiveshadows"),
            has_depth_bias: is_on("usedepthbias"),
            has_strong_depth_bias: said("useveryhighdepthbias").or(unsaid.has_strong_depth_bias),
            glow: number("emissiveintensity", 1.0),
            ignores_exposure: is_on("bypassexposure"),
            is_bound: number("isemitterbound", 1.0) > 0.0,
            darkens_at_night: said("darkenatnight").or(unsaid.darkens_at_night),
            pictures: three("subimagesize", 0.0).map(|own| own.map(|count| count as u32)).and_then(
                |[columns, rows, count]| {
                    let all = columns * rows;
                    (all > 0).then_some([columns, rows, if count > 0 { count } else { all }])
                },
            ),
            sheet: Some(entry.value("textureatlas").trim())
                .filter(|own| !own.is_empty())
                .map(str::to_owned),
            afar: unsaid.afar.map(|own| Afar::of(entry, own)),
            thins: Said::of(entry),
        }
    }
}

impl Run {
    /// None: the state that plays keeps it off for good.
    fn of(
        entry: &Node,
        index: usize,
        state: Option<&State>,
        sequences: &Sequences,
        ends: Ends,
    ) -> Option<Self> {
        let Some(state) = state else { return Some(Self::Own) };
        let need = entry.need();
        if need != 0 && need & state.bits == 0 {
            return None;
        }
        match Self::windows(state, index, ends) {
            // Another sequence starts it.
            None if sequences.starts(index) => None,
            own => own.or(Some(Self::Own)),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Emitter {
    /// The .rdp, in lower case, as the .cfg names it.
    pub file: String,
    /// The file that names it, and its number among the PARTICLE entries there.
    pub cfg: String,
    pub entry: usize,
    /// Where it stands, as for `parts::Part::place`.
    pub place: Place,
    /// From the outside to the inside. An effect whose own joint is not in the model is not there; one that is in a
    /// file that hangs on such a joint stays at its place.
    pub hung: Vec<Hung>,
    pub look: Look,
    pub run: Run,
    /// What the files that hold it wait for, and it itself (the last). All have to let it through.
    pub gates: Vec<Gate>,
    /// What moves it by itself, as for `parts::Part::turns`.
    pub turns: Vec<Turn>,
}

/// What an entry says about when it runs and how it looks. None: what plays keeps it off for good.
/// *shade*: the colour of what holds it. An effect takes only the alpha of that and begins with a colour of its own, or
/// with white (Anno1800.exe 0x141cb59d0 and 0x141cb5a2e; Anno117.exe 0x1424c66fa and 0x1424c676e).
pub(crate) fn read(
    (index, entry): (usize, &Node),
    shade: Option<[f64; 4]>,
    state: Option<&State>,
    sequences: &Sequences,
    unsaid: &Unsaid,
) -> (Look, Option<Run>, Option<Gate>) {
    let mut look = Look::of(entry, unsaid);
    let gate = Gate::of(entry, state, false);
    let alpha = shade.map_or(1.0, |own| own[3]);
    let own = shaded(None, entry, state, false).map(|own| own.map(|own| own * alpha));
    let own = own.unwrap_or([1.0, 1.0, 1.0, alpha]);
    look.tint = std::array::from_fn(|axis| look.tint[axis] * own[axis]);
    let run = Run::of(entry, index, state, sequences, unsaid.ends);
    (look, run, gate)
}

pub(crate) fn named(entry: &Node) -> String {
    entry.value("filename").replace('\\', "/").trim().to_lowercase()
}

/// A DAMAGE_TRANSFORM: how an entry grows with the damage of its object, which goes from 0 to 255.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Growth {
    pub from: f64,
    pub to: f64,
    pub scales: [f64; 2],
}

impl Growth {
    pub(crate) fn of(entry: &Node) -> Option<Self> {
        let step = entry.steps().find(|step| step.is_type("DAMAGE_TRANSFORM"))?;
        let number = |name, without| step.number(name).unwrap_or(without);
        Some(Self {
            from: number("startdamage", 0.0),
            to: number("enddamage", 255.0),
            scales: [number("startscale", 1.0), number("endscale", 1.0)],
        })
    }

    /// Its scale; 0: it is not there.
    pub fn at(&self, damage: f64) -> f64 {
        if damage < self.from {
            return 0.0;
        }
        let share = if self.to > self.from {
            ((damage - self.from) / (self.to - self.from)).min(1.0)
        } else {
            1.0
        };
        self.scales[0] + (self.scales[1] - self.scales[0]) * share
    }
}

/// An effect of a file by itself, for what a viewer sets on fire.
#[derive(Clone, Debug)]
pub struct Fire {
    pub emitter: Emitter,
    /// None: it does not change with the damage.
    pub growth: Option<Growth>,
}

/// The effects that are there while *root*, the file *cfg*, plays that *sequence*. Nothing is asked of all else that
/// belongs to it: beside the volcano of Anno 117 lies an .ifo of a hundred megabytes.
pub fn played(cfg: &str, root: &Node, sequence: i64, game: &Game) -> Vec<Emitter> {
    let sequences = Sequences::read(root);
    let state = sequences.playing(&Play { sequence: Some(sequence), ..Play::default() });
    let mut found = Vec::new();
    for (index, entry) in root.entries("particles", "PARTICLE").enumerate() {
        let (look, run, gate) =
            read((index, entry), None, state.as_ref(), &sequences, game.unsaid());
        let Some(run) = run.filter(|_| look.tint[3] > 0.0) else { continue };
        found.push(Emitter {
            file: named(entry),
            cfg: cfg.to_owned(),
            entry: index,
            place: entry.place(0).0,
            hung: Vec::new(),
            look,
            run,
            gates: gate.into_iter().collect(),
            turns: Vec::new(),
        });
    }
    found
}

/// The effects of the file *cfg*; with *only* the first whose .rdp has that name, which then stands at the origin.
pub fn fires(cfg: &str, only: Option<&str>, game: &Game) -> Vec<Fire> {
    let cfg = game.loaded_cfg(&resolved("", cfg));
    let Ok(bytes) = game.bytes(&cfg) else { return Vec::new() };
    let root = Node::read(&String::from_utf8_lossy(&bytes));
    let wanted = only.map(|name| format!("/{name}.rdp"));
    let mut found = Vec::new();
    for (index, entry) in root.entries("particles", "PARTICLE").enumerate() {
        let file = named(entry);
        if wanted.as_ref().is_some_and(|name| !file.ends_with(name.as_str())) {
            continue;
        }
        let own = entry.place(0).0;
        let place =
            if only.is_some() { Place { scale: own.scale, ..Place::default() } } else { own };
        let emitter = Emitter {
            file,
            cfg: cfg.clone(),
            entry: index,
            place,
            hung: Vec::new(),
            look: Look::of(entry, game.unsaid()),
            run: Run::Own,
            gates: Vec::new(),
            turns: Vec::new(),
        };
        found.push(Fire { emitter, growth: Growth::of(entry) });
        if only.is_some() {
            break;
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sequence::Play;

    const TEXT: &str = "<Config><Particles><Config><ConfigType>PARTICLE</ConfigType><FileName>data\\Smoke.rdp</FileName>
        <TimeScale>2</TimeScale><Color><x>0.5</x><y>1</y><z>1</z></Color><SubImageSize><x>4</x><y>2</y></SubImageSize>
        </Config><Config><ConfigType>PARTICLE</ConfigType></Config><Config><ConfigType>PARTICLE</ConfigType>
        <Transformer><Config><ConfigType>DAMAGE_TRANSFORM</ConfigType><StartDamage>55</StartDamage>
        <StartScale>0.5</StartScale></Config></Transformer></Config></Particles><Sequences><Config>
        <ConfigType>SEQUENCE</ConfigType><SequenceID>0</SequenceID><Speed>2</Speed><TrackElement><Type>1</Type>
        <ParticleID>0</ParticleID><StartTime>1000</StartTime><EndTime>3000</EndTime></TrackElement><TrackElement>
        <EndTime>4000</EndTime></TrackElement></Config><Config><ConfigType>SEQUENCE</ConfigType>
        <SequenceID>9</SequenceID><TrackElement><Type>1</Type><ParticleID>1</ParticleID></TrackElement></Config></Sequences></Config>";

    #[test]
    fn an_effect_thins_out_as_its_file_says() {
        let unsaid =
            Afar { near: 10.0, far: 40.0, kept: 0.3, size: 0.5, grows: [10.0, 1.0, 100.0, 1.0] };
        let of = |text: &str| {
            let own = Afar::of(&Node::read(text), unsaid);
            [own.near, own.far, own.kept * 255.0, own.size]
                .map(|own| (own * 1000.0).round() / 1000.0)
        };
        assert_eq!(of(""), [10.0, 40.0, 76.0, 0.5]);
        let said =
            "<WorstLoDDistance;>300</WorstLoDDistance;><WorstLoDDensity;>1</WorstLoDDensity;>";
        assert_eq!(of(said), [10.0, 255.0, 255.0, 0.5]);
        assert_eq!(of("<WorstLoDDistance;>99.9</WorstLoDDistance;>")[1], 99.0);
        let root =
            Node::read("<Config><DistanceScaleEndScale;>3</DistanceScaleEndScale;></Config>");
        let entry = root.child("config").unwrap();
        assert_eq!(Afar::of(entry, unsaid).grows, [10.0, 1.0, 100.0, 3.0]);
    }

    #[test]
    fn an_entry_can_bring_its_own_picture() {
        let sheet = |text: &str| Look::of(&Node::read(text), &Unsaid::default()).sheet;
        let own = sheet("<TextureAtlas>data\\Fly.psd</TextureAtlas>");
        assert_eq!(own.unwrap(), "data\\Fly.psd");
        let without = [sheet("<TextureAtlas></TextureAtlas>"), sheet("<Alpha>1</Alpha>")];
        assert_eq!(without, [None, None]);
    }

    #[test]
    fn a_sequence_starts_its_effects() {
        let root = Node::read(TEXT);
        let sequences = Sequences::read(&root);
        let state = sequences.playing(&Play::default());
        let entries: Vec<&Node> = root.entries("particles", "PARTICLE").collect();
        let read = |index: usize| {
            let shade = Some([0.5, 0.5, 0.5, 1.0]); // only its alpha counts
            read((index, entries[index]), shade, state.as_ref(), &sequences, &Unsaid::default())
        };
        let (look, run, gate) = read(0);
        let run = run.unwrap();
        assert_eq!(
            (look.speed, look.tint, look.pictures),
            (2.0, [0.5, 1.0, 1.0, 1.0], Some([4, 2, 8]))
        );
        assert_eq!(
            [0.0, 0.5, 1.0, 1.5, 2.75].map(|at| run.since(at)),
            [None, Some(0.0), Some(0.5), None, Some(0.25)]
        );
        assert!(gate.is_none() && read(1).1.is_none());
        assert_eq!(read(2).1, Some(Run::Own));
        assert_eq!(named(entries[0]), "data/smoke.rdp");
        let growth = Growth::of(entries[2]).unwrap();
        assert_eq!(
            [0.0, 55.0, 155.0, 255.0].map(|damage| growth.at(damage)),
            [0.0, 0.5, 0.75, 1.0]
        );
    }
}
