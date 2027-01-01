//! Anno 117: which lava rivers a model shows, and when their lava runs.
//!
//! Two assets have them: a volcano, which shows the rivers of its own island where they lie around it, and a River
//! asset, whose rivers are all there is to see of it. When the lava runs says the phase of the volcano that plays the
//! shown sequence (`phases::Phase::lava`). PROVEN: cLavaTimer (0x142565e52) is the time since the start that the
//! volcano set (0x1422e9cc0), in seconds, negative while the lava does not run. A phase whose lava fades in begins
//! as if it had stopped 300 s ago (0x142d30cee) and starts it anew at FadeStartTime (0x142d2eea9); one without lava
//! stops it the same way. A phase that fades it out does the opposite: the only shipped one plays no sequence, so
//! no picture here shows it. Under any other sequence only the rivers that are marked as lasting show, by the
//! shader's own rule. A River asset has no phase:
//! its lava is shown as it is when all of it has flowed out. The twin of app/lava_scene_117.py.
mod numbers;
mod rivers;

pub use numbers::Numbers;
pub use rivers::{CORNER_FLOATS, Flags, Island, River, Terrain};

use crate::game::Game;
use crate::operands::written;
use crate::program::Program;

/// The timer, in seconds, of lava that a phase finds stopped.
fn stopped(game: &Game) -> Result<f64, String> {
    let program = Program::open(&game.exe())?;
    // sub rbx, 300000; cmp byte ptr [rdi+0C0h], 0
    let found = written(&program, 0x1_42D3_0CEE, "4881eb????????80bfc000000000", [3]);
    let [ago] = found.ok_or("how long ago stopped lava has stopped, in the exe")?;
    Ok(-f64::from(u32::from_le_bytes(ago)) / 1000.0)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Lava {
    pub rivers: Vec<River>,
    pub terrain: Terrain,
    pub flags: Flags,
    pub numbers: Numbers,
    /// The place of the island that is the 0 of the scene, which is mirrored along x.
    pub origin: [f64; 3],
    /// Seconds since the lava broke out when the clock is 0.
    pub started: f64,
    /// Its island, and whether the lava runs.
    pub told: String,
}

impl Lava {
    /// Of the object that the assets *guids* place, while it plays that *sequence*. None: it has none. Err: what was NOT
    /// FOUND.
    pub fn of(game: &Game, guids: &[i64], sequence: Option<i64>) -> Result<Option<Self>, String> {
        let phases = game.phases()?;
        let volcano = guids.iter().find(|own| phases.volcanoes.contains(own));
        if volcano.is_none() && !guids.iter().any(|own| phases.rivers.contains(own)) {
            return Ok(None);
        }
        let flags = Flags::read(game)?;
        let numbers = Numbers::read(game)?;
        let islands = phases.islands.get_or_init(|| rivers::islands(game, phases, flags));
        let islands = islands.as_ref().map_err(String::clone)?;
        if let Some(volcano) = volcano {
            let own = islands.iter().find_map(|own| Some((own, own.places.get(volcano)?)));
            let (island, (origin, turned)) =
                own.ok_or("no island has the lava rivers of this volcano")?;
            if turned[..3].iter().any(|&own| own != 0.0) {
                return Err(format!("the volcano of {} stands turned: {turned:?}", island.path));
            }
            let phase = sequence.and_then(|own| phases.playing(own));
            let runs = phase.and_then(|own| Some((&own.name, own.start - own.lava?)));
            let told = match runs {
                Some((phase, started)) => {
                    format!("in the phase {phase}, {started:.1} s after it broke out")
                }
                None => "not running: lasting rivers only".into(),
            };
            let started = match runs {
                Some((_, started)) => started,
                None => stopped(game)?,
            };
            return Ok(Some(Self::new(island, flags, numbers, *origin, started, &told)));
        }
        let island = islands.first().ok_or("no island has lava rivers")?;
        let speed =
            numbers.of("cLavaSpreadSpeed").filter(|&own| own > 0.0).ok_or("cLavaSpreadSpeed")?;
        let reach = island.rivers.iter().map(|own| own.length() + own.offset).fold(0.0, f64::max);
        // Twice the time that the last front needs: all of it has long arrived.
        let started = 2.0 * reach / speed;
        let longest = island.rivers.iter().max_by(|a, b| a.length().total_cmp(&b.length()));
        let points = &longest.ok_or("no lava rivers")?.points;
        // The asset's splash plays at the 0 of the scene: on the lava, near the sea.
        let inner = points.get(1..points.len() - 1).unwrap_or_default().iter();
        let shore =
            inner.min_by(|a, b| a.place[1].total_cmp(&b.place[1])).unwrap_or(&points[0]).place;
        Ok(Some(Self::new(
            island,
            flags,
            numbers,
            shore,
            started,
            "a River asset, when all has flowed out",
        )))
    }

    fn new(
        own: &Island,
        flags: Flags,
        numbers: Numbers,
        origin: [f64; 3],
        started: f64,
        told: &str,
    ) -> Self {
        let told = format!("{} lava rivers of {}: {told}", own.rivers.len(), own.path);
        Self {
            rivers: own.rivers.clone(),
            terrain: own.terrain.clone(),
            flags,
            numbers,
            origin,
            started,
            told,
        }
    }

    /// The lowest and the highest corner around its rivers, in the scene.
    pub fn bounds(&self) -> [[f64; 3]; 2] {
        let mut found = [[f64::MAX; 3], [f64::MIN; 3]];
        for own in self.rivers.iter().flat_map(|own| &own.points) {
            let [x, y, z]: [f64; 3] =
                std::array::from_fn(|axis| own.place[axis] - self.origin[axis]);
            for (axis, at) in [-x, y, z].into_iter().enumerate() {
                found[0][axis] = found[0][axis].min(at);
                found[1][axis] = found[1][axis].max(at);
            }
        }
        found
    }
}
