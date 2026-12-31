//! What the mod loader of the game does with a mod: the tree a file is changed
//! in, the paths that find the places, and the changes themselves.
//!
//! Taken over from the owner's Anno asset viewer (`anno-rda-extract`,
//! `rust/files/src`, state c374b0d4 of 31 December 2026), where it was written
//! from the game's own loader. The files in `patch`, and `json`, `disk`,
//! `inside` and `inflate`, are as they stand there (only laid out by the rules of
//! this project); what the viewer has around
//! them is replaced by the few lines in this file.

pub mod applied;
pub mod disk;
pub mod inflate;
pub mod inside;
pub mod json;
pub mod mods;
pub mod patch;

/// The two games the mod loader serves. The mod tool is for Anno 1800.
pub mod game {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Which {
        Anno117,
        Anno1800,
    }
}

pub(crate) mod extract {
    /// As zlib has it.
    pub(crate) fn crc32(bytes: &[u8]) -> u32 {
        !bytes.iter().fold(!0, |own, byte| {
            (0..8).fold(own ^ u32::from(*byte), |own, _| {
                (own >> 1) ^ (0xEDB8_8320 & (own & 1).wrapping_neg())
            })
        })
    }
}
