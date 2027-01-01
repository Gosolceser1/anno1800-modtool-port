//! How large a part counts when a game leaves out what is too small on the screen (`least_size`).
//! PROVEN, each class of the games says it itself, times the scale of all that is around it:
//! - a model or a prop: the longest edge of its mesh; the first MODEL of a file counts twice (Anno
//!   1800: 0x141cb1690, Anno 117: 0x14ab4f970).
//! - a cloth: in Anno 1800 the middle one of the three edges (0x14f9168d0), in Anno 117 a share of
//!   the sum of the two longest (0x14a49f040).
//! - a decal: twice the largest of its `Extents`, but never less than a number (0x141ca0180,
//!   0x14a4defa0). In Anno 117 it is asked a second time (0x1424def40), by the box around it as it
//!   lies in the world (0x1424de14e), and has to be large enough both times.
//!
//! A file can say that its parts are never too small (`LeastSize::holds`): then all are endless
//! (0x141cbf7b3, 0x14abb65ed). The second question for a decal does not know of that.
use crate::game::{Game, Which};
use crate::operands::{float, loads, written};
use crate::parts::{Kind, Part};
use crate::program::Program;
use crate::rdm;

/// cmp rax, rbx; jne; mov [rbx+15Ch], so many times
const FIRST_1800: (u64, &str) = (0x1_41CB_1725, "48 3b c3 75 0a c7 83 5c 01 00 00 ?? ?? ?? ??");
/// cmp rax, rbx; jne; mov [rbx+188h], so many times
const FIRST_117: (u64, &str) = (0x1_4AB4_F9D5, "48 39 d8 75 0a c7 83 88 01 00 00 ?? ?? ?? ??");
/// comiss xmm3, xmm1; jbe; movaps xmm6, xmm1; movaps xmm1, xmm3; comiss xmm6, xmm2; ja;
/// movaps xmm6, xmm1; minss xmm6, xmm2: the middle one of three.
const MIDDLE: (u64, &str) =
    (0x1_4F91_6948, "0f 2f d9 76 06 0f 28 f1 0f 28 cb 0f 2f f2 77 07 0f 28 f1 f3 0f 5d f2");
/// vmaxss xmm2, xmm1, xmm8; vmovaps; vaddss xmm3, xmm2, xmm7; vmulss xmm1, xmm3, [share]
const SUM: (u64, &str) =
    (0x1_4A49_F0E9, "c4 c1 72 5f d0 c5 78 28 44 24 40 c5 ea 58 df c5 e2 59 0d ?? ?? ?? ??");
/// movss xmm1, [least]; addss xmm6, xmm6; maxss xmm1, xmm6
const DECAL_1800: (u64, &str) = (0x1_41CA_01A6, "f3 0f 10 0d ?? ?? ?? ?? f3 0f 58 f6 f3 0f 5f ce");
/// vmovss xmm1, [least]; vaddss xmm2, xmm6, xmm6
const DECAL_117: (u64, &str) = (0x1_4A4D_EFC7, "c5 fa 10 0d ?? ?? ?? ?? c5 ca 58 d6");
/// vmovss xmm0, [least]; vaddss xmm1, xmm2, xmm2; vmovss xmm2, [rbx+2Ch]
const AGAIN: (u64, &str) = (0x1_424D_EFA8, "c5 fa 10 05 ?? ?? ?? ?? c5 ea 58 ca c5 fa 10 53 2c");

#[derive(Clone, Copy, Debug, PartialEq)]
enum Cloth {
    Middle,
    /// So much of the sum of its two longest edges.
    Longest(f64),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PartSize {
    /// So many times the first MODEL of a file counts.
    first: f64,
    cloth: Cloth,
    /// A decal is never smaller.
    decal: f64,
    /// The same where it is asked again; None: Anno 1800.
    again: Option<f64>,
}

impl PartSize {
    pub fn read(game: &Game) -> Result<Self, String> {
        let program = Program::open(&game.exe())?;
        let own = match game.which {
            Which::Anno1800 => Self::of_1800(&program),
            Which::Anno117 => Self::of_117(&program),
        };
        own.ok_or_else(|| "NOT FOUND, how large a part counts: all are drawn".into())
    }

    fn of_1800(program: &Program) -> Option<Self> {
        let [first] = written(program, FIRST_1800.0, FIRST_1800.1, [11])?;
        let [decal] = loads(program, DECAL_1800.0, DECAL_1800.1, [8])?;
        program.located(MIDDLE.0, MIDDLE.1)?;
        Some(Self { first: float(first), cloth: Cloth::Middle, decal, again: None })
    }

    fn of_117(program: &Program) -> Option<Self> {
        let [first] = written(program, FIRST_117.0, FIRST_117.1, [11])?;
        let [decal] = loads(program, DECAL_117.0, DECAL_117.1, [8])?;
        let [again] = loads(program, AGAIN.0, AGAIN.1, [8])?;
        let [share] = loads(program, SUM.0, SUM.1, [23])?;
        let cloth = Cloth::Longest(share);
        Some(Self { first: float(first), cloth, decal, again: Some(again) })
    }

    /// Of a *part* with that *mesh* as it is drawn. *is_excused*: its file says that its parts are
    /// never too small.
    pub fn of(&self, part: &Part, mesh: &rdm::Model, is_excused: bool) -> f64 {
        let own = if is_excused { f64::INFINITY } else { self.once(part, mesh) };
        own.min(self.as_it_lies(part.kind, &part.place.matrix()))
    }

    /// The most that something of that *kind* counts by the way it lies in the world, however large it is.
    pub fn as_it_lies(&self, kind: Kind, matrix: &[f64; 16]) -> f64 {
        match self.again.filter(|_| kind == Kind::Decal) {
            Some(least) => largest(box_around(matrix)).max(least),
            None => f64::INFINITY,
        }
    }

    /// The same without the second question of Anno 117 for a decal, which goes by the way it lies.
    pub fn once(&self, part: &Part, mesh: &rdm::Model) -> f64 {
        let matrix = part.place.matrix();
        let scale: [f64; 3] = std::array::from_fn(|axis| {
            matrix[4 * axis..][..3].iter().map(|own| own * own).sum::<f64>().sqrt()
        });
        if let (Kind::Decal, Some(own)) = (part.kind, part.extents) {
            // Its own size is in its place: what is left is the scale of what is around it.
            let around = |axis: usize| if own[axis] > 0.0 { scale[axis] / own[axis] } else { 0.0 };
            return self.of_decal(own) * largest(std::array::from_fn(around));
        }
        let edges = edges(mesh);
        largest(scale)
            * match part.kind {
                Kind::Cloth => self.of_cloth(edges),
                Kind::Model if part.entry == 0 => self.first * largest(edges),
                _ => largest(edges),
            }
    }

    fn of_cloth(&self, mut edges: [f64; 3]) -> f64 {
        edges.sort_by(f64::total_cmp);
        let [_, middle, longest] = edges;
        match self.cloth {
            Cloth::Middle => middle,
            Cloth::Longest(share) => share * (middle + longest),
        }
    }

    fn of_decal(&self, extents: [f64; 3]) -> f64 {
        self.decal.max(2.0 * largest(extents))
    }
}

fn largest(own: [f64; 3]) -> f64 {
    own.into_iter().fold(0.0, f64::max)
}

/// The edges of the box around a *mesh*.
fn edges(mesh: &rdm::Model) -> [f64; 3] {
    let (mut low, mut high) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for own in mesh.meshes.iter().flat_map(|own| &own.positions) {
        for axis in 0..3 {
            low[axis] = low[axis].min(own[axis].into());
            high[axis] = high[axis].max(own[axis].into());
        }
    }
    std::array::from_fn(|axis| high[axis] - low[axis])
}

/// The edges of the upright box around a cube from -1 to 1 that stands as that *matrix* says.
fn box_around(matrix: &[f64; 16]) -> [f64; 3] {
    std::array::from_fn(|axis| (0..3).map(|own| 2.0 * matrix[4 * own + axis].abs()).sum())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cfg::{Node, Place};

    const OF_1800: PartSize =
        PartSize { first: 2.0, cloth: Cloth::Middle, decal: 4.0, again: None };
    const OF_117: PartSize =
        PartSize { first: 2.0, cloth: Cloth::Longest(0.5), decal: 4.0, again: Some(4.0) };

    /// A mesh with these edges.
    fn mesh(own: [f32; 3]) -> rdm::Model {
        let mesh = rdm::Mesh { positions: vec![[0.0; 3], own], ..rdm::Mesh::default() };
        rdm::Model {
            meshes: vec![mesh],
            materials: Vec::new(),
            skeleton: Vec::new(),
            is_skinned: false,
        }
    }

    #[test]
    fn the_shortest_edge_of_a_cloth_never_counts() {
        let edges = edges(&mesh([3.0, 0.5, 2.0]));
        assert_eq!([OF_1800, OF_117].map(|own| own.of_cloth(edges)), [2.0, 2.5]);
    }

    #[test]
    fn a_small_decal_counts_as_the_least() {
        assert_eq!(OF_117.of_decal([0.5, 1.0, 0.2]), 4.0);
        assert_eq!(OF_1800.of_decal([0.5, 1.0, 3.0]), 6.0);
    }

    #[test]
    fn the_box_around_what_lies_askew_is_larger() {
        let text = "<a><Rotation.y>0.3826834</Rotation.y><Rotation.w>0.9238795</Rotation.w></a>";
        let turned = Node::read(text).children[0].place(0).0; // by 45 degrees
        let own = box_around(&Place { scale: [1.0, 0.5, 1.0], ..turned }.matrix());
        let wanted = [8.0_f64.sqrt(), 1.0, 8.0_f64.sqrt()];
        assert!(own.iter().zip(wanted).all(|(own, wanted)| (own - wanted).abs() < 1e-6), "{own:?}");
    }

    #[test]
    #[ignore = "needs the games"]
    fn each_game_has_its_own_rule() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(folder.as_ref()).unwrap();
            let own = PartSize::read(&game).unwrap();
            println!("{:?}: {own:?}", game.which);
            assert_eq!(own, if game.which == Which::Anno117 { OF_117 } else { OF_1800 });
        }
    }
}
