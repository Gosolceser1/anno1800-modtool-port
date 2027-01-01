//! Places in the middle of long work for the card where pictures may go on meanwhile. Who does such
//! work a little with every picture says how (`by`); for all others these do nothing. Who pauses
//! has to give back what was bound to the card.
//!
//! Never inside something that draws, nor between a change of UNPACK_ALIGNMENT and its way back:
//! depth, blend, cull, scissor and that number are not among what is given back.
use std::cell::Cell;

/// Told whether there is nothing to do but to wait; whether somebody else could go on meanwhile.
pub type Pauses = fn(waits: bool) -> bool;

thread_local! {
    static HOW: Cell<Option<Pauses>> = const { Cell::new(None) };
}

/// This thread pauses so from now on; None: no more.
pub fn by(own: Option<Pauses>) {
    HOW.set(own);
}

/// Pictures may go on, if enough was done for this one.
pub fn gives() {
    if let Some(own) = HOW.get() {
        own(false);
    }
}

/// Let pictures go on until that *is_done*; without somebody else that could, it is not asked.
pub fn until(is_done: impl Fn() -> bool) {
    while let Some(own) = HOW.get() {
        if is_done() || !own(true) {
            return;
        }
    }
}
