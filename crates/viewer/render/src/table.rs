//! All materials of a model in one table on the card. A shader picks the look of what it draws by
//! its number, so that parts of different materials are one call: the driver takes longer for a
//! change of a texture or a setting than the card for the part. Anno 117 gives its materials as
//! one number too (0x142625ea0). The shaders stay as they are: `Table::shader` puts the names of
//! what is in the table in the place of their settings. It needs textures without units
//! (ARB_bindless_texture); a card without them draws material by material.
use std::ffi::c_void;
use std::fmt::Write;
use std::ops::Range;

use crate::gather::Alike;
use crate::gl::*;
use crate::mesh::Mesh;
use crate::scene::{Alpha, Block, Material, Value};
use crate::usual;

const LOOKS: u32 = 0; // the place of the table among the storage buffers
const COPIED: u32 = 1; // and that of the looks of all rows
const ROW: usize = 4; // words; the table's rows begin at whole ones

/// What the shader is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Use {
    Scene,
    /// `u_casts`: 0 what a camera sees, 1 what casts a shadow, 2 the ways of the faces, 3 what casts one of a lamp.
    Depth,
}

/// One draw, as the card reads it (DrawElementsIndirectCommand).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Command {
    pub count: u32,
    pub copies: u32,
    pub first: u32,
    pub vertex: i32,
    /// The number of its look, or behind those the first of its `Rows`: gl_BaseInstanceARB in the
    /// shader.
    pub look: u32,
}

/// The copies as the card gets them. In front is a row for each look, so that a number of a row
/// says too whether it is one of a copy; every block with copies has rows of its own.
#[derive(Default)]
pub struct Rows {
    pub copies: Vec<[f32; 4]>,
    /// The look of each row of a copy.
    looks: Vec<u32>,
}

impl Rows {
    /// The *blocks* get the numbers of their new rows.
    pub fn new(blocks: &mut [Block], copies: &[[f32; 4]], looks: &[usize]) -> Self {
        let mut own = Self::default();
        if blocks.iter().all(|own| own.copies.is_none()) {
            return own;
        }
        own.copies.resize(looks.len(), [0.0; 4]);
        for block in blocks {
            let Some(range) = &mut block.copies else { continue };
            let from = own.copies.len() as u32;
            own.copies.extend_from_slice(&copies[range.start as usize..range.end as usize]);
            *range = from..own.copies.len() as u32;
            own.looks.resize(own.copies.len() - looks.len(), looks[block.material] as u32);
        }
        own
    }
}

/// glMultiDrawElementsIndirectCount: how many draws there are stands in a buffer of the card.
type Counted = unsafe extern "system" fn(u32, u32, *const c_void, isize, i32, i32);

macro_rules! more {
    ($($name:ident($($kind:ty),*) $(-> $gives:ty)?;)*) => {
        /// The functions that not every card has.
        #[allow(non_snake_case)]
        #[derive(Clone, Copy)]
        pub struct More {
            $(pub(crate) $name: unsafe extern "system" fn($($kind),*) $(-> $gives)?,)*
            /// Of OpenGL 4.6; None: the draws that are left out stay, as empty ones.
            counted: Option<Counted>,
        }

        impl More {
            /// None: the driver has not all of them.
            ///
            /// # Safety
            /// As for `Gl::load`.
            pub unsafe fn load(find: Loader) -> Option<Self> {
                Some(Self { $($name: {
                    let there = find(stringify!($name));
                    if there.is_null() { return None; }
                    // SAFETY: the driver's function has this shape: glcorearb.h, glext.h.
                    unsafe { std::mem::transmute::<
                        *const c_void,
                        unsafe extern "system" fn($($kind),*) $(-> $gives)?,
                    >(there) }
                },)*
                    counted: {
                        let there = find("glMultiDrawElementsIndirectCount");
                        // SAFETY: as above.
                        (!there.is_null()).then(|| unsafe {
                            std::mem::transmute::<*const c_void, Counted>(there)
                        })
                    },
                })
            }
        }
    };
}

more! {
    glGetTextureHandleARB(u32) -> u64;
    glMakeTextureHandleResidentARB(u64);
    glMakeTextureHandleNonResidentARB(u64);
    glBindBufferBase(u32, u32, u32);
    glMultiDrawElementsIndirect(u32, u32, *const c_void, i32, i32);
    glDispatchCompute(u32, u32, u32);
    glMemoryBarrier(u32);
    glBindImageTexture(u32, u32, i32, u8, i32, u32, u32);
}

/// A member of a row: its name in the shaders, its kind there, how many, and where it is.
struct Member {
    name: String,
    kind: &'static str,
    count: usize,
    at: usize,
}

/// How a row is laid out (std430).
#[derive(Default)]
struct Layout {
    members: Vec<Member>,
    words: usize,
}

impl Layout {
    /// *size* words, at a multiple of *step*.
    fn add(&mut self, name: &str, kind: &'static str, count: usize, [size, step]: [usize; 2]) {
        let at = self.words.next_multiple_of(step);
        // Behind a single one of three the next number takes the fourth word.
        let is_three = count == 1 && kind.ends_with("vec3");
        self.words = at + if is_three { 3 } else { size * count };
        self.members.push(Member { name: name.to_owned(), kind, count, at });
    }

    /// The words that the row takes.
    fn row(&self) -> usize {
        self.words.next_multiple_of(ROW)
    }
}

/// The kind of a *value* in a shader, the numbers of one, and the words and the step of one.
fn kind(value: &Value) -> (&'static str, usize, [usize; 2]) {
    match value {
        Value::Ints(1, _) => ("int", 1, [1, 1]),
        Value::Ints(2, _) => ("ivec2", 2, [2, 2]),
        Value::Ints(..) => ("ivec3", 3, [4, 4]),
        Value::Floats(1, _) => ("float", 1, [1, 1]),
        Value::Floats(2, _) => ("vec2", 2, [2, 2]),
        Value::Floats(3, _) => ("vec3", 3, [4, 4]),
        Value::Floats(..) => ("vec4", 4, [4, 4]),
        Value::Uints4(_) => ("uvec4", 4, [4, 4]),
        Value::Matrices3(_) => ("mat3", 9, [12, 4]),
        Value::Matrices4(_) => ("mat4", 16, [16, 4]),
    }
}

/// The numbers of a *value* as words.
fn words(value: &Value) -> Vec<u32> {
    match value {
        Value::Ints(_, own) => own.iter().map(|&one| one as u32).collect(),
        Value::Uints4(own) => own.clone(),
        Value::Floats(_, own) | Value::Matrices3(own) | Value::Matrices4(own) => {
            own.iter().map(|one| one.to_bits()).collect()
        }
    }
}

/// Write *value* into the *row* from the word *at* on.
fn put(row: &mut [u32], at: usize, value: &Value) {
    let (_, parts, [size, _]) = kind(value);
    for (number, own) in words(value).chunks(parts).enumerate() {
        let from = at + number * size;
        if let Value::Matrices3(_) = value {
            // Each column stands in four words.
            for (column, own) in own.chunks(3).enumerate() {
                row[from + 4 * column..][..own.len()].copy_from_slice(own);
            }
        } else {
            row[from..][..own.len()].copy_from_slice(own);
        }
    }
}

pub struct Table {
    more: More,
    buffer: u32,
    draws: u32,
    /// The look of each row that a draw can begin at: first the looks themselves, then `Rows::looks`. So no shader has to
    /// know how many there are, and its text is the same for all models: the driver builds a new text for a second or two.
    copied: u32,
    /// The first row that is one of a copy.
    looks: u32,
    layout: Layout,
    /// The units of the textures that are in it.
    units: Vec<u32>,
    resident: Vec<u64>,
}

/// What a row has beside the settings of the material. The first one lets the rows of the card
/// begin at whole ones too.
const FIRST: &str = "own_first";
const HOLES: &str = "own_holes"; // u_mode of a depth pass
const TAKES: &str = "own_takes"; // the shade in corners
const CONTACT: &str = "own_contact"; // the contact shadows
const SCROLL: &str = "own_scroll"; // Material
const PUSH: &str = "own_push"; // Caster
const LIMIT: &str = "own_limit";
const LAMP_LIMIT: &str = "own_lamp_limit";
const EDGE_LIMIT: &str = "own_edge_limit"; // Corner::limit

impl Table {
    /// The *materials*, which all have the same settings (`usual::complete`), and those that are
    /// *alike* once. None: they do not fit into a table.
    pub fn new(
        gl: &Gl,
        more: More,
        materials: &[Material],
        alike: &Alike,
        copied: &Rows,
    ) -> Option<Self> {
        let mut layout = Layout::default();
        layout.add(FIRST, "vec4", 1, [ROW; 2]);
        for (name, value) in &materials.first()?.settings {
            let (kind, parts, size) = kind(value);
            layout.add(name, kind, words(value).len() / parts, size);
        }
        for (name, kind) in [
            (HOLES, "int"),
            (TAKES, "int"),
            (CONTACT, "float"),
            (SCROLL, "float"),
            (PUSH, "float"),
            (LIMIT, "float"),
            (LAMP_LIMIT, "float"),
            (EDGE_LIMIT, "float"),
        ] {
            layout.add(name, kind, 1, [1, 1]);
        }
        let all = || materials.iter().flat_map(|own| &own.textures);
        // All that one can have, so that the shaders are the same texts for every model.
        let mut units: Vec<u32> = all().map(|own| own.0).chain(usual::pictures()).collect();
        units.sort_unstable();
        units.dedup();
        for unit in &units {
            layout.add(&format!("own_picture_{unit}"), "uvec2", 1, [2, 2]);
        }
        let mut own = Self {
            more,
            buffer: 0,
            draws: 0,
            copied: 0,
            looks: if copied.looks.is_empty() { u32::MAX } else { materials.len() as u32 },
            layout,
            units,
            resident: Vec::new(),
        };
        // One that a material does not have is not read; it gets another one all the same.
        let usual: Option<Vec<u64>> = own
            .units
            .clone()
            .iter()
            .map(|unit| all().find(|one| one.0 == *unit).or_else(|| all().next()))
            .map(|one| own.handle(one?.1))
            .collect();
        let rows = usual.and_then(|usual| own.rows(materials, alike, &usual));
        let Some(rows) = rows else {
            own.forget(gl);
            return None;
        };
        gl.makes_buffer(&mut own.buffer);
        gl.makes_buffer(&mut own.draws);
        gl.makes_buffer(&mut own.copied);
        gl.glBindBuffer(STORAGE_BUFFER, own.copied);
        let all: Vec<u32> = (0..materials.len() as u32).chain(copied.looks.clone()).collect();
        gl.fills_buffer(STORAGE_BUFFER, &all, STATIC_DRAW);
        gl.glBindBuffer(STORAGE_BUFFER, own.buffer);
        gl.fills_buffer(STORAGE_BUFFER, &rows, STATIC_DRAW);
        gl.glBindBuffer(STORAGE_BUFFER, 0);
        Some(own)
    }

    fn rows(&mut self, materials: &[Material], alike: &Alike, usual: &[u64]) -> Option<Vec<u32>> {
        let mut rows = vec![0; self.layout.row() * materials.len()];
        // Behind the first.
        let places: Vec<usize> = self.layout.members.iter().skip(1).map(|own| own.at).collect();
        for (at, own) in materials.iter().enumerate().filter(|own| alike.looks[own.0] == own.0) {
            let row = &mut rows[at * self.layout.row()..][..self.layout.row()];
            let one = |own: f32| Value::Floats(1, vec![own]);
            let is = |own: bool| Value::Ints(1, vec![own.into()]);
            let more = [
                is(own.alpha == Alpha::Mask),
                is(own.corner.takes),
                one(u8::from(own.corner.takes_contact).into()),
                one(own.scroll as f32),
                one(own.caster.push),
                one(own.caster.limit),
                one(own.caster.lamp_limit),
                one(own.corner.limit.unwrap_or(own.caster.depth_limit)),
            ];
            let all = own.settings.iter().map(|own| &own.1).chain(&more);
            all.zip(&places).for_each(|(value, &at)| put(row, at, value));
            for (number, unit) in self.units.clone().iter().enumerate() {
                // The last one counts, as it does in a unit.
                let own = own.textures.iter().rfind(|own| own.0 == *unit);
                let handle = own.map_or(Some(usual[number]), |own| self.handle(own.1))?;
                let at = places[own_settings(materials) + more.len() + number];
                row[at..at + 2].copy_from_slice(&[handle as u32, (handle >> 32) as u32]);
            }
        }
        Some(rows)
    }

    /// The number of a *texture* without a unit; from then on it stays as it is.
    fn handle(&mut self, texture: u32) -> Option<u64> {
        // SAFETY: the context is current on this thread (`Gl::load`); numbers only.
        let handle = unsafe { (self.more.glGetTextureHandleARB)(texture) };
        if handle == 0 {
            return None;
        }
        if !self.resident.contains(&handle) {
            // SAFETY: the context is current on this thread (`Gl::load`); the driver gave this
            // handle and has not made it resident yet.
            unsafe { (self.more.glMakeTextureHandleResidentARB)(handle) };
            self.resident.push(handle);
        }
        Some(handle)
    }

    /// The shader *text*, reading from the table what is in it.
    pub fn shader(&self, text: &str, is_vertex: bool, what: Use) -> String {
        let text = text.replace("\r\n", "\n");
        let look = if is_vertex { "copied_looks[gl_BaseInstanceARB]" } else { "v_look" };
        let mut head = String::from(
            "#extension GL_ARB_shader_storage_buffer_object : require\n\
             #extension GL_ARB_bindless_texture : require\n",
        );
        if is_vertex {
            head += "#extension GL_ARB_shader_draw_parameters : require\n";
            head += "#extension GL_ARB_shading_language_420pack : require\n";
        }
        head += "struct Look {\n";
        for Member { name, kind, count, .. } in &self.layout.members {
            let many = if *count > 1 { format!("[{count}]") } else { String::new() };
            _ = writeln!(head, "    {kind} {name}_in{many};");
        }
        head += "};\nlayout(std430) readonly buffer Looks { Look looks_in[]; };\n";
        if is_vertex {
            _ = writeln!(
                head,
                "layout(std430, binding = {COPIED}) readonly buffer Copied {{ int copied_looks[]; }};"
            );
        }
        head += if is_vertex { "flat out int v_look;\n" } else { "flat in int v_look;\n" };
        let of = |name: &str| format!("looks_in[{look}].{name}_in");
        match what {
            Use::Scene => {
                head += "uniform int u_shaded;\nuniform float u_scrolled;\n";
                head += "uniform float u_sss_shown;\n";
                _ = writeln!(head, "#define u_sss_factor (u_sss_shown * {})", of(CONTACT));
                _ = writeln!(head, "#define u_has_ssao (u_shaded * {})", of(TAKES));
                // Whole textures drop out.
                _ = writeln!(head, "#define u_uv_scroll fract(u_scrolled * {})", of(SCROLL));
            }
            Use::Depth => {
                head += "uniform int u_casts;\n";
                let has = self.layout.members.iter().any(|own| own.name == "u_alpha_cutoff");
                // Of soft edges the limit where a pixel has one sample.
                let is_soft = self.layout.members.iter().any(|own| own.name == "u_soft_alpha");
                let seen = if has { of("u_alpha_cutoff") } else { "0.5".into() };
                let soft = of("u_soft_alpha");
                let seen =
                    if is_soft { format!("({soft}.y > 0.0 ? {soft}.z : {seen})") } else { seen };
                let (sun, lamp) = (of(LIMIT), of(LAMP_LIMIT));
                head += "#define u_by_texture (u_casts == 1 || u_casts == 3)\n";
                _ = writeln!(
                    head,
                    "#define u_mode (u_casts == 1 ? int({sun} > 0.0) : u_casts == 3 ? \
                     int({lamp} > 0.0) : {})",
                    of(HOLES)
                );
                _ = writeln!(
                    head,
                    "#define u_alpha_cutoff (u_casts == 1 ? {sun} : u_casts == 3 ? {lamp} : \
                     u_casts == 2 ? {} : {seen})",
                    of(EDGE_LIMIT)
                );
                _ = writeln!(
                    head,
                    "#define u_caster_offset (u_casts % 2 == 1 ? {} : 0.0)",
                    of(PUSH)
                );
            }
        }
        let mut body = String::with_capacity(text.len());
        for line in text.split_inclusive('\n') {
            match self.instead(line, what) {
                Some(None) => {}
                Some(Some((name, member, is_picture))) => {
                    let own = of(&member);
                    let own = if is_picture { format!("sampler2D({own})") } else { own };
                    _ = writeln!(head, "#define {name} {own}");
                }
                None => body.push_str(line),
            }
        }
        if is_vertex {
            let begin = "void main() {\n";
            body = body.replacen(begin, &format!("{begin}    v_look = {look};\n"), 1);
        }
        // Behind the version and what else has to be first.
        let first = body
            .split_inclusive('\n')
            .scan(0, |at, line| {
                *at += line.len();
                Some((*at, line.starts_with("#version") || line.starts_with("#extension")))
            })
            .filter(|own| own.1)
            .last()
            .map_or(0, |own| own.0);
        body.insert_str(first, &head);
        body
    }

    /// What stands in the place of a *line* that declares a setting of the table: its name, the
    /// member, whether that is a texture; Some(None): `shader` has said it. None: it stays.
    fn instead(&self, line: &str, what: Use) -> Option<Option<(String, String, bool)>> {
        let mut parts = line.strip_prefix("uniform ")?.split_whitespace();
        let (kind, name) = (parts.next()?, parts.next()?.split([';', '[']).next()?);
        let said: &[&str] = match what {
            Use::Scene => &["u_has_ssao", "u_uv_scroll", "u_sss_factor"],
            Use::Depth => &["u_mode", "u_alpha_cutoff", "u_caster_offset", "u_by_texture"],
        };
        if said.contains(&name) {
            return Some(None);
        }
        if kind == "sampler2D" {
            let unit = usual::unit(name).filter(|own| self.units.contains(own))?;
            return Some(Some((name.into(), format!("own_picture_{unit}"), true)));
        }
        let own = self.layout.members.iter().find(|own| own.name == name)?;
        Some(Some((name.into(), own.name.clone(), false)))
    }

    /// Take the *commands* of a pass; `draw` draws some of them.
    pub fn take(&self, gl: &Gl, commands: &[Command]) {
        self.again(gl);
        gl.fills_buffer(INDIRECT_BUFFER, commands, STREAM_DRAW);
    }

    /// Room for so *many* draws that a shader makes (`sorts`). They are empty where the card cannot
    /// be told how many there are.
    pub fn has_room(&self, gl: &Gl, many: usize) {
        self.again(gl);
        let bytes = many * size_of::<Command>();
        match self.more.counted {
            None => gl.fills_buffer(INDIRECT_BUFFER, &vec![0_u8; bytes], STREAM_DRAW),
            Some(_) => gl.makes_room(INDIRECT_BUFFER, bytes, STREAM_DRAW),
        }
    }

    /// Let *sort* fill the draws: their buffer on the card.
    pub fn sorts(&self, gl: &Gl, sort: impl FnOnce(&More, u32)) {
        sort(&self.more, self.draws);
        gl.glBindBuffer(INDIRECT_BUFFER, self.draws);
    }

    /// Another model was drawn in between: what this one has taken counts again.
    pub fn again(&self, gl: &Gl) {
        // SAFETY: the context is current on this thread (`Gl::load`); numbers only.
        unsafe { (self.more.glBindBufferBase)(STORAGE_BUFFER, LOOKS, self.buffer) };
        // SAFETY: the context is current on this thread (`Gl::load`); numbers only.
        unsafe { (self.more.glBindBufferBase)(STORAGE_BUFFER, COPIED, self.copied) };
        gl.glBindBuffer(INDIRECT_BUFFER, self.draws);
    }

    /// Draw that *range* of the *commands* that it has taken, with the program that is bound.
    /// *bound*: as in `Mesh::draw`.
    pub fn draw(
        &self,
        gl: &Gl,
        mesh: &Mesh,
        commands: &[Command],
        range: Range<usize>,
        bound: &mut u32,
    ) {
        let is_copied = |own: &Command| own.look >= self.looks;
        let mut from = range.start;
        for run in commands[range].chunk_by(|a, b| is_copied(a) == is_copied(b)) {
            mesh.bind(gl, is_copied(&run[0]), bound);
            self.draw_all(from..from + run.len());
            from += run.len();
        }
    }

    /// Draw what a shader left of that *range*, which stands at its beginning: number *at* of the
    /// numbers in *counts* says how many. All of them are of copies or none is.
    pub fn draw_left(
        &self,
        gl: &Gl,
        mesh: &Mesh,
        (range, is_copied): (Range<usize>, bool),
        (counts, at): (u32, usize),
        bound: &mut u32,
    ) {
        mesh.bind(gl, is_copied, bound);
        let Some(draws) = self.more.counted else { return self.draw_all(range) };
        let from = std::ptr::without_provenance(range.start * size_of::<Command>());
        gl.glBindBuffer(PARAMETER_BUFFER, counts);
        // SAFETY: as in `draw_all`; a shader wrote how many there are, and the driver
        // draws no more than the range has.
        unsafe { draws(TRIANGLES, UNSIGNED_INT, from, 4 * at as isize, range.len() as i32, 0) };
        gl.glBindBuffer(PARAMETER_BUFFER, 0);
    }

    fn draw_all(&self, range: Range<usize>) {
        let from = std::ptr::without_provenance(range.start * size_of::<Command>());
        let many = range.len() as i32;
        // SAFETY: the context is current on this thread (`Gl::load`); the commands were taken
        // (`take`, `sorts`), made from blocks that `fits` has checked.
        unsafe { (self.more.glMultiDrawElementsIndirect)(TRIANGLES, UNSIGNED_INT, from, many, 0) };
    }

    pub fn forget(&mut self, gl: &Gl) {
        for handle in self.resident.drain(..) {
            // SAFETY: the context is current on this thread (`Gl::load`); it was made resident
            // above and is drained here, so only once.
            unsafe { (self.more.glMakeTextureHandleNonResidentARB)(handle) };
        }
        gl.deletes_buffers(&[self.buffer, self.draws, self.copied]);
        (self.buffer, self.draws, self.copied) = (0, 0, 0);
    }
}

fn own_settings(materials: &[Material]) -> usize {
    materials.first().map_or(0, |own| own.settings.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_block_with_copies_has_rows_of_its_own() {
        let block = |material, copies| Block { material, corners: 0..3, copies, middle: [0.0; 3] };
        let mut all = [block(2, Some(1..3)), block(0, None), block(1, Some(1..3))];
        let copies = [[0.0; 4], [1.0; 4], [2.0; 4]];
        let own = Rows::new(&mut all, &copies, &[0, 0, 2]);
        assert_eq!(all.map(|own| own.copies), [Some(3..5), None, Some(5..7)]);
        assert_eq!(own.copies[3..], [[1.0; 4], [2.0; 4], [1.0; 4], [2.0; 4]]);
        assert_eq!(own.looks, [2, 2, 0, 0]);
        let mut alone = [block(0, None)];
        assert!(Rows::new(&mut alone, &copies, &[0]).copies.is_empty());
    }

    #[test]
    fn a_row_is_laid_out_as_the_card_reads_it() {
        let mut own = Layout::default();
        for value in [
            Value::Ints(1, vec![7]),
            Value::Floats(3, vec![1.0; 3]),
            Value::Floats(1, vec![2.0]),
            Value::Floats(2, vec![3.0; 4]),
            Value::Matrices3(vec![4.0; 9]),
        ] {
            let (kind, parts, size) = kind(&value);
            own.add("one", kind, words(&value).len() / parts, size);
        }
        let places: Vec<usize> = own.members.iter().map(|own| own.at).collect();
        assert_eq!(places, [0, 4, 7, 8, 12]);
        assert_eq!((own.members[3].count, own.row()), (2, 24));
    }

    #[test]
    fn a_column_of_a_matrix_stands_in_four_words() {
        let mut row = [0; 12];
        put(&mut row, 0, &Value::Matrices3((1..10).map(|own| own as f32).collect()));
        assert_eq!(row.map(f32::from_bits)[..7], [1.0, 2.0, 3.0, 0.0, 4.0, 5.0, 6.0]);
    }
}
