//! The lens flare of the sun in Anno 1800: 15 pieces of one picture on the line from the sun through the middle of the
//! screen, which the shipped light.fx draws (`SunLensFlare`). Anno 117 has none.
//!
//! PROVEN in the exe: the object of the light makes the pieces in its preparation (0x141e78050): fifteen calls of
//! 0x141e79d20, which turns dots of the picture into shares of it and puts 32 bytes into a list at +0x178. Their numbers
//! wander through registers there, so that stretch is followed (`followed`) instead of read place by place. For each
//! picture 0x141e79df0 puts the sun on the screen (`far`), and tells how much is left of the flare (`power`). The pass
//! (0x141e496a0) draws it by day only, after the particles.
use crate::followed::{Memory, Processor, RDI};
use crate::game::{Game, Which};
use crate::operands::{loads, place, written};
use crate::program::Program;
use crate::volume_rules::wide;

/// What the stretch does is a few hundred instructions; this only stops one that goes round.
const MOST_STEPS: usize = 4096;
/// Where the stretch begins: it empties the list, and the first piece follows.
const BEGINS: (u64, &str) = (
    0x1_41E7_8878,
    "488b87780100004889 8780010000 f30f1005???????? f30f11442428 0f57c9 f30f114c2420",
);
/// Behind the last piece: whether the picture is there, else its path.
const ENDS: (u64, &str) = (0x1_41E7_8B3C, "4883bf9001000000 75?? 488d15???????? 488d4def");
/// Of the list in that object: its begin and end, and the end of its room.
const LIST: [u64; 3] = [0x178, 0x180, 0x188];
const EACH: usize = 32;

#[derive(Clone, Debug, PartialEq)]
pub struct SunFlare {
    /// As the shader takes them: where a piece lies in the picture (x, y, wide, high), its place on the screen (here
    /// still 0), its size, and how far along the line it lies (1: on the sun, 0: in the middle of the screen).
    pub pieces: Vec<[f32; 8]>,
    pub picture: String,
    /// So far away the sun stands.
    pub far: f64,
    /// The flare fades with that power of the sun's way from the middle.
    pub power: f64,
    /// Half the angle that the sun takes in the sky; no file has it.
    pub outer: f64,
}

impl SunFlare {
    /// Err: what was NOT FOUND.
    pub fn read(game: &Game) -> Result<Self, String> {
        if game.which != Which::Anno1800 {
            return Err("only Anno 1800 has a flare of the sun".into());
        }
        let program = Program::open(&game.exe())?;
        let number = |at, code, end, what: &str| {
            loads(&program, at, code, [end]).map(|[own]| own).ok_or(format!("{what} in the exe"))
        };
        let (end, code) =
            program.located(ENDS.0, ENDS.1).ok_or("the end of the sun's flare in the exe")?;
        let picture = place(end, &code, 17, 17).and_then(|at| wide(&program, at));
        let outer = written(&program, 0x1_4F90_1F78, "c78184000000???????? c78188000000", [6]);
        Ok(Self {
            pieces: pieces(&program, end)?,
            picture: picture.ok_or("the picture of the sun's flare")?,
            far: number(
                0x1_41E7_9EA2,
                "410f57e6 f30f1005???????? 410f57d6",
                12,
                "how far the sun is",
            )?,
            power: number(
                0x1_41E7_A0B0,
                "0f118bc8010000 f30f100d????????",
                15,
                "the fading of the sun's flare",
            )?,
            outer: outer
                .map(|[own]| f32::from_le_bytes(own).into())
                .ok_or("the size of the sun in the exe")?,
        })
    }
}

/// What the stretch up to *end* puts into the list.
fn pieces(program: &Program, end: u64) -> Result<Vec<[f32; 8]>, String> {
    let (begin, _) =
        program.located(BEGINS.0, BEGINS.1).ok_or("the pieces of the sun's flare in the exe")?;
    let mut memory = Memory::new(program);
    let [object, list] = [(); 2].map(|()| memory.block());
    memory.keep(object + LIST[0], list, 8);
    // Nothing is made anew while there is room.
    memory.keep(object + LIST[2], list + 0x1000, 8);
    let mut processor = Processor::new(&mut memory, begin);
    processor.registers[RDI] = object;
    while processor.address != end {
        if processor.steps > MOST_STEPS {
            return Err(format!("{begin:#x} does not come to its end"));
        }
        processor.step()?;
    }
    let last = memory.bytes(object + LIST[1], 8);
    let last = u64::from_le_bytes(last.try_into().expect("8 bytes"));
    let size =
        last.checked_sub(list).filter(|own| (1..=0x1000).contains(own) && own % EACH as u64 == 0);
    let raw = memory.bytes(list, size.ok_or("the list of the sun's flare")? as usize);
    let one = |own: &[u8; EACH]| {
        std::array::from_fn(|at| {
            f32::from_le_bytes(own[4 * at..4 * at + 4].try_into().expect("4 bytes"))
        })
    };
    Ok(raw.as_chunks::<EACH>().0.iter().map(one).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs the installed game: ANNO_1800"]
    fn the_exe_makes_the_pieces_of_the_sun_s_flare() {
        let game = Game::open(std::env::var_os("ANNO_1800").unwrap().as_ref()).unwrap();
        let own = SunFlare::read(&game).unwrap();
        println!("{} {} {} {}", own.picture, own.far, own.power, own.outer);
        own.pieces.iter().for_each(|one| println!("{one:?}"));
        assert_eq!(own.pieces.len(), 15);
        // The two at the sun: the right half of the upper row, larger and not turned, and the left quarter.
        assert_eq!(own.pieces[0], [0.5, 0.0, 0.25, 0.5, 0.0, 0.0, 0.45, 1.0]);
        assert_eq!(own.pieces[1], [0.0, 0.0, 0.25, 0.5, 0.0, 0.0, 0.54, 1.35]);
        for [x, y, wide, high, .., size, _] in &own.pieces {
            assert!(x + wide <= 1.0 && y + high <= 1.0 && *size > 0.0);
        }
        assert!(own.picture.ends_with("flares.psd") && own.far > 1e5 && own.power == 2.0);
        assert!(own.outer > 0.0 && own.outer < 0.5);
    }
}
