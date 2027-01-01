//! Cloth of Anno 117 fades with its own distance, well before the building that it hangs on is
//! gone.
//!
//! PROVEN (Anno117.exe, 0x14231c490): the camera's angle (view +0x694) times `ObjectViewDistance`
//! (+0xd0) gives a reach. The cloth is whole up to a share of it (0x14231c57e), and gone from a
//! larger share on (0x14231c51e), neither nearer than a least distance of its own. In between it
//! goes evenly. The distance is that of the place of the cloth's own transform (0x14231c8d5). What
//! is left below a millionth is not drawn (0x14acc8822).
//!
//! UNKNOWN: how the half gone cloth looks. Which of its shaders is taken then is decided in
//! copy-protected code (0x14a4905c0), which we do not take apart.
use crate::game::{Game, Which};
use crate::operands::loads;
use crate::program::Program;
use crate::quality::Reach;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClothAfar {
    /// The share of the reach and the least metres, up to which it is whole and from which it is
    /// gone.
    whole: [f64; 2],
    gone: [f64; 2],
    /// `ObjectViewDistance`.
    objects: f64,
}

impl ClothAfar {
    /// None: Anno 1800, where no such rule was found. Err: what was not found; then none fades.
    pub fn read(game: &Game) -> Option<Result<Self, String>> {
        if game.which != Which::Anno117 {
            return None;
        }
        let found = |program: &Program| {
            let reach = Reach::of(game)?;
            let gone = loads(program, 0x1_4231_C51E, "c5c2590d????????c5fa1005????????", [8, 16])?;
            let whole = "c5c2590d????????c5fa5cd6c5fa1005????????";
            let whole = loads(program, 0x1_4231_C57E, whole, [8, 20])?;
            Some(Self { whole, gone, objects: reach.now(game.which)?.objects })
        };
        let told = || "NOT FOUND, how cloth of Anno 117 fades: it is always there".to_owned();
        Some(Program::open(&game.exe()).and_then(|own| found(&own).ok_or_else(told)))
    }

    /// How much is there of a cloth so many metres away; *angle*: `unit_scale::scale` of the
    /// camera.
    pub fn share(&self, far: f64, angle: f64) -> f64 {
        let ends = |[share, least]: [f64; 2]| least.max(angle * self.objects * share);
        let (whole, gone) = (ends(self.whole), ends(self.gone));
        ((far - gone) / (whole - gone)).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_goes_between_two_distances() {
        let own = ClothAfar { whole: [0.4, 250.0], gone: [0.6, 350.0], objects: 1000.0 };
        assert_eq!(own.share(400.0, 1.0), 1.0);
        assert!((own.share(500.0, 1.0) - 0.5).abs() < 1e-9);
        assert_eq!(own.share(600.0, 1.0), 0.0);
        // With a small angle the least metres count.
        assert_eq!(own.share(250.0, 0.1), 1.0);
        assert_eq!(own.share(350.0, 0.1), 0.0);
    }

    #[test]
    #[ignore = "reads the installed games of ANNO_GAMES"]
    fn only_anno_117_has_it() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let own = ClothAfar::read(&game);
            assert_eq!(own.is_some(), game.which == Which::Anno117);
            let Some(own) = own.map(Result::unwrap) else { continue };
            println!("{own:?}");
            assert!((0..2).all(|at| 0.0 < own.whole[at] && own.whole[at] < own.gone[at]));
        }
    }
}
