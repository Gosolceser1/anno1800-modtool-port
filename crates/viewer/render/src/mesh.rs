//! The corners of a model on the graphics card, and drawing some of them.
use std::collections::HashMap;
use std::ffi::c_void;
use std::ops::Range;

use crate::gl::*;
use crate::scene::{Block, Corners, Simpler};

const FLOAT_BYTES: usize = size_of::<f32>();
/// The attributes of a corner in scene.vert, and with bones: number, how many numbers.
const PLAIN: [(u32, u8); 3] = [(0, 3), (1, 2), (4, 3)];
const SKINNED: [(u32, u8); 5] = [(0, 3), (1, 2), (4, 3), (2, 4), (3, 4)];
/// What a copy has of its own.
const COPY: u32 = 9;
/// What a corner without them has to read as 0: OpenGL gives a 1 as the fourth number, which
/// would put it at the place of a person, or on a bone.
const ZERO: std::ops::RangeInclusive<u32> = COPY..=15;

/// One vertex array for the blocks that are there once, one for those with copies.
#[derive(Default)]
pub struct Mesh {
    arrays: [u32; 2],
    buffers: Vec<u32>,
    /// Where the corners of each block are on the card.
    places: HashMap<Range<u32>, u32>,
    /// How many numbers the first three streams have: corners, list, `Corners::more`.
    many: [usize; 3],
    pub skinned: bool,
}

impl Mesh {
    /// What is next to each other in *order*, the blocks of a picture, is so on the card too: then
    /// it is one draw.
    /// *simpler*: behind them, its list from `Mesh::behind` on.
    pub fn new<'a>(
        gl: &Gl,
        corners: &Corners,
        order: impl IntoIterator<Item = &'a Block>,
        simpler: &Simpler,
    ) -> Self {
        let count = (corners.numbers.len() / corners.each()) as u32;
        let behind: Vec<u32> = simpler.first_like.iter().map(|own| own + count).collect();
        let (first_like, places) = arranged(corners.first_like, order);
        let mut own = Self {
            arrays: [0; 2],
            buffers: vec![0; 3 + corners.more.len()],
            many: [
                corners.numbers.len(),
                first_like.len(),
                corners.more.first().map_or(0, |own| own.numbers.len()),
            ],
            places,
            skinned: corners.skinned,
        };
        gl.makes_arrays(&mut own.arrays);
        gl.makes_buffers(&mut own.buffers);
        let [main, list, copies, more @ ..] = own.buffers.as_slice() else { return own };
        gl.glBindVertexArray(own.arrays[0]);
        fill_both(gl, ARRAY_BUFFER, *main, corners.numbers, &simpler.numbers);
        fill(gl, ARRAY_BUFFER, *copies, corners.copies);
        fill_both(gl, ELEMENT_BUFFER, *list, &first_like, &behind);
        for (at, (buffer, stream)) in more.iter().zip(corners.more).enumerate() {
            let behind = simpler.more.get(at).map_or(&[][..], Vec::as_slice);
            fill_both(gl, ARRAY_BUFFER, *buffer, stream.numbers, behind);
        }
        for (array, copied) in own.arrays.into_iter().zip([false, true]) {
            gl.glBindVertexArray(array);
            gl.glBindBuffer(ELEMENT_BUFFER, *list);
            reads(gl, *main, if corners.skinned { &SKINNED } else { &PLAIN });
            for (buffer, stream) in more.iter().zip(corners.more) {
                reads(gl, *buffer, stream.attributes);
            }
            if copied {
                reads(gl, *copies, &[(COPY, 4)]); // in the place of a stream with them
                gl.glVertexAttribDivisor(COPY, 1);
            }
        }
        gl.glBindVertexArray(0);
        own
    }

    /// What all draws need that is no part of the vertex arrays.
    pub fn begin(gl: &Gl) {
        for number in ZERO {
            gl.glVertexAttrib4f(number, 0.0, 0.0, 0.0, 0.0);
        }
    }

    /// Draw *blocks* one after the other, with a single call for all that are there once. The
    /// calls are what a big model costs the processor. *bound*: the vertex array that is bound, 0
    /// at the beginning.
    pub fn draw<'a>(&self, gl: &Gl, blocks: impl IntoIterator<Item = &'a Block>, bound: &mut u32) {
        let (mut counts, mut firsts) = (Vec::new(), Vec::new());
        let mut ends = 0; // the last one of *counts*
        for block in blocks {
            let Some(&place) = self.places.get(&block.corners) else { continue };
            let count = (block.corners.end - block.corners.start) as i32;
            let first = offset(place as usize * size_of::<u32>());
            let Some(copies) = &block.copies else {
                match counts.last_mut() {
                    Some(last) if ends == place => *last += count,
                    _ => {
                        counts.push(count);
                        firsts.push(first);
                    }
                }
                ends = place + count as u32;
                continue;
            };
            self.draw_once(gl, &mut counts, &mut firsts, bound); // those before it come first
            self.bind(gl, true, bound);
            // SAFETY: the context is current on this thread (`Gl::load`); `fits` has checked
            // that neither the block, its corners nor its copies lie past the end of the
            // buffers.
            unsafe {
                (gl.glDrawElementsInstancedBaseInstance)(
                    TRIANGLES,
                    count,
                    UNSIGNED_INT,
                    first,
                    (copies.end - copies.start) as i32,
                    copies.start,
                );
            }
        }
        self.draw_once(gl, &mut counts, &mut firsts, bound);
    }

    fn draw_once(
        &self,
        gl: &Gl,
        counts: &mut Vec<i32>,
        firsts: &mut Vec<*const c_void>,
        bound: &mut u32,
    ) {
        if counts.is_empty() {
            return;
        }
        self.bind(gl, false, bound);
        let many = counts.len() as i32;
        let (all, places) = (counts.as_ptr(), firsts.as_ptr());
        // SAFETY: the context is current on this thread (`Gl::load`); both lists have *many*
        // numbers, and `fits` has checked that no block and no corner lies past the end of the
        // buffers.
        unsafe { (gl.glMultiDrawElements)(TRIANGLES, all, UNSIGNED_INT, places, many) };
        counts.clear();
        firsts.clear();
    }

    /// Fetch the corners, the list and the first of the further streams back from the card, which
    /// has to finish its work first.
    pub fn fetch(&self, gl: &Gl) -> (Vec<f32>, Vec<u32>, Vec<f32>) {
        let [numbers, list, more] = self.many;
        let (mut numbers, mut list, mut more) =
            (vec![0.0; numbers], vec![0; list], vec![0.0; more]);
        let [first, second, _, others @ ..] = self.buffers.as_slice() else {
            return Default::default();
        };
        gl.glBindVertexArray(0);
        read_back(gl, *first, &mut numbers);
        read_back(gl, *second, &mut list);
        others.first().into_iter().for_each(|own| read_back(gl, *own, &mut more));
        (numbers, list, more)
    }

    /// Put the *numbers* of whole corners there, from the corner *first* on. What is not whole
    /// or goes beyond them is left out.
    pub fn rewrite(&self, gl: &Gl, first: usize, numbers: &[f32]) {
        let each = if self.skinned { &SKINNED[..] } else { &PLAIN[..] };
        let each: usize = each.iter().map(|own| usize::from(own.1)).sum();
        let Some(&corners) = self.buffers.first() else { return };
        let is_whole = numbers.len().is_multiple_of(each);
        if !is_whole || first * each + numbers.len() > self.many[0] {
            return;
        }
        gl.glBindBuffer(ARRAY_BUFFER, corners);
        gl.fills_part(ARRAY_BUFFER, first * each * FLOAT_BYTES, numbers);
    }

    /// Where the list of the simpler meshes begins on the card.
    pub fn behind(&self) -> u32 {
        self.many[1] as u32
    }

    /// Where the corners of *block* are on the card.
    pub fn place(&self, block: &Block) -> u32 {
        self.places.get(&block.corners).copied().unwrap_or_default()
    }

    pub fn bind(&self, gl: &Gl, copied: bool, bound: &mut u32) {
        let array = self.arrays[usize::from(copied)];
        if *bound != array {
            gl.glBindVertexArray(array);
            *bound = array;
        }
    }

    pub fn forget(&mut self, gl: &Gl) {
        gl.deletes_buffers(&self.buffers);
        gl.deletes_arrays(&self.arrays);
        *self = Self::default();
    }
}

/// What the buffers of a mesh hold.
trait Number {}
impl Number for f32 {}
impl Number for u32 {}

fn read_back<T: Number>(gl: &Gl, buffer: u32, to: &mut [T]) {
    if !to.is_empty() {
        let bytes = size_of_val(to) as isize;
        gl.glBindBuffer(ARRAY_BUFFER, buffer);
        // SAFETY: the context is current on this thread (`Gl::load`); the driver writes at most as many
        // bytes as the list has, and every bit pattern is a `Number`.
        unsafe { (gl.glGetBufferSubData)(ARRAY_BUFFER, 0, bytes, to.as_mut_ptr().cast()) };
    }
}

/// The corners of the blocks in that *order*, and where those of each block are now.
fn arranged<'a>(
    first_like: &[u32],
    order: impl IntoIterator<Item = &'a Block>,
) -> (Vec<u32>, HashMap<Range<u32>, u32>) {
    let (mut found, mut places) = (Vec::with_capacity(first_like.len()), HashMap::new());
    for block in order {
        places.entry(block.corners.clone()).or_insert_with(|| {
            let place = found.len() as u32;
            let own = block.corners.start as usize..block.corners.end as usize;
            found.extend_from_slice(&first_like[own]);
            place
        });
    }
    (found, places)
}

/// Let the bound vertex array read *attributes* one after the other from *buffer*.
fn reads(gl: &Gl, buffer: u32, attributes: &[(u32, u8)]) {
    let each: usize = attributes.iter().map(|&(_number, parts)| usize::from(parts)).sum();
    let mut before = 0;
    for &(number, parts) in attributes {
        let (step, from) = (each * FLOAT_BYTES, before * FLOAT_BYTES);
        gl.reads_floats(buffer, number, i32::from(parts), step, from);
        before += usize::from(parts);
    }
}

fn fill<T: Copy>(gl: &Gl, kind: u32, buffer: u32, values: &[T]) {
    gl.glBindBuffer(kind, buffer);
    gl.fills_buffer(kind, values, STATIC_DRAW);
}

/// The same with those *behind* them.
fn fill_both<T: Copy>(gl: &Gl, kind: u32, buffer: u32, values: &[T], behind: &[T]) {
    if behind.is_empty() {
        return fill(gl, kind, buffer, values);
    }
    let first = size_of_val(values);
    gl.glBindBuffer(kind, buffer);
    gl.makes_room(kind, first + size_of_val(behind), STATIC_DRAW);
    gl.fills_part(kind, 0, values);
    gl.fills_part(kind, first, behind);
}

/// Bytes into a buffer, as OpenGL wants them told.
fn offset(bytes: usize) -> *const c_void {
    std::ptr::without_provenance(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_corners_lie_as_they_are_drawn() {
        let block = |corners| Block { corners, ..Block::default() };
        let order = [block(3..6), block(0..3), block(3..6)];
        let (found, places) = arranged(&[7, 8, 9, 1, 2, 3], &order);
        assert_eq!(found, [1, 2, 3, 7, 8, 9]);
        assert_eq!((places[&(3..6)], places[&(0..3)]), (0, 3));
    }
}
