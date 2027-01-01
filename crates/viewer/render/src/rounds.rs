//! What is in pieces is drawn in rounds. Each round has a table of where the pieces are; a piece
//! that is cut into stories or broken into chunks shows another one of them in each.
use std::ops::Range;

use crate::gl::*;
use crate::usual;

/// The ends of a story, and the ground that something sinks into: gl_ClipDistance of scene.vert.
const CLIPS: [u32; 3] = [4, 5, 7];
/// What a cut takes away.
const CUT: u32 = 6;
const CLIP: u32 = 0x3000;

#[derive(Clone, Debug, PartialEq)]
pub struct Round {
    /// The texture with the table (scene.vert, u_piece_moves).
    pub table: u32,
    /// The same of the picture before, or this one when it fits no longer.
    pub before: u32,
    /// The first corners of the blocks that show something in it, in order. None: all do.
    pub blocks: Option<Vec<u32>>,
}

impl Round {
    /// Whether something of those *corners* is shown, of one block or of several in a row.
    pub fn draws(&self, corners: &Range<u32>) -> bool {
        self.blocks.as_ref().is_none_or(|own| {
            let next = own.partition_point(|&first| first < corners.start);
            own.get(next).is_some_and(|&first| first < corners.end)
        })
    }
}

/// All *rounds* in their order, or one None when there are none.
pub(crate) fn all(rounds: &[Round]) -> impl Iterator<Item = Option<&Round>> {
    let once = rounds.is_empty().then_some(None);
    rounds.iter().map(Some).chain(once)
}

/// Before the draws of a *round*: `end` comes after the last one. *cuts*: the settings of the
/// frame have a plane that cuts the model (u_slice).
pub(crate) fn begin(gl: &Gl, round: Option<&Round>, cuts: bool) {
    if cuts {
        gl.glEnable(CLIP + CUT);
    }
    let Some(round) = round else { return };
    CLIPS.iter().for_each(|clip| gl.glEnable(CLIP + clip));
    gl.glActiveTexture(TEXTURE0 + crate::movement::THEN_PIECES);
    gl.glBindTexture(TEXTURE_2D, round.before);
    gl.glActiveTexture(TEXTURE0 + usual::unit("u_piece_moves").unwrap_or_default());
    gl.glBindTexture(TEXTURE_2D, round.table);
}

pub(crate) fn end(gl: &Gl) {
    let all = CLIPS.iter().chain([&CUT]);
    all.for_each(|clip| gl.glDisable(CLIP + clip));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_round_draws_what_has_a_block_in_it() {
        let own = Round { table: 1, before: 1, blocks: Some(vec![3, 12]) };
        assert_eq!(
            [0..3, 3..6, 0..6, 6..12, 6..15].map(|at| own.draws(&at)),
            [false, true, true, false, true]
        );
        assert!(Round { table: 1, before: 1, blocks: None }.draws(&(0..3)));
        assert!(!Round { table: 1, before: 1, blocks: Some(Vec::new()) }.draws(&(0..3)));
    }
}
