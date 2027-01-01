//! Works out what a function of an Anno exe writes to memory, by following it.
//!
//! Some numbers of the engine stand nowhere in the file as they are: the function that stores them is scrambled (jumps
//! through computed addresses, values put together from pieces). Here such a function is followed one instruction at a
//! time on a copy of memory, and the caller reads the result. The processor runs no code of the game, and nothing
//! outside of `Memory` changes. An instruction that is not known ends it: a guess would give a wrong number. The twin
//! of app/exe_interpreter.py.
mod memory;
mod numbers;
mod processor;
mod vectors;

pub(crate) use memory::Memory;
pub(crate) use processor::{Processor, RAX, RCX, RDI};

/// The address that the followed function returns to.
pub(crate) const RETURNED: u64 = 0x30_0000_0000;

type Done<T = ()> = Result<T, String>;
