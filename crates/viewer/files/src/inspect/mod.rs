//! Looks at the files of a game, and at folders that were extracted, for someone who wants to know: whether the archives
//! are whole, which of them has a file, whether two folders are the same. Nothing of the games is changed.
mod archives;
pub mod changes;
mod index;
mod named;
mod sums;
mod trees;
pub mod unified;

pub use archives::{Audit, Layer, Layers, audit, find, layers};
pub use index::{Beside, Told, beside_list, order, told};
pub use named::{Named, lost, named};
pub use sums::{Listed, SUMS, Sums, sha1, verify, write};
pub use trees::{Compared, compare, extra};

/// A file that is not the same at two places, and its bytes at each.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Differs {
    pub name: String,
    pub sizes: [u64; 2],
}

/// How much is done.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub done: usize,
    pub all: usize,
}
