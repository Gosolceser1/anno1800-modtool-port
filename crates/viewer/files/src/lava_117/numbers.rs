//! The numbers of Anno 117's flowing lava. The twin of app/lava_numbers_117.py.
//!
//! Most stand in cbInlandWaterGlobal, which the constructor of the material MT_INLANDWATER fills. It is scrambled in the
//! file, so what it leaves is worked out by following it. The order and the names of the fields come from the shipped
//! constants_inland_water.fxh, whose text the game builds its own shaders from.
//!
//! PROVEN in Anno117.exe: constructor 0x14257e590, called at 0x1422b5c3d with memory of 0x328 bytes; the buffer lies at
//! object + 0x70. MAX_RIVER_FLOW_SPEED is a define that 0x1426ae090 adds. cIWWaveSpeed is 1.0 unless a river has
//! IWF_USE_GLOBAL_SHADING. A stretch of lava is cut into 5 pieces (0x14251390b).
use crate::followed::{Memory, Processor, RAX, RCX, RETURNED};
use crate::game::Game;
use crate::operands::{float, loads, place};
use crate::program::Program;
use crate::shader_text::ShaderText;

const CONSTANTS: &str = "data/shaders/include/constants_inland_water.fxh";
const BUFFER: &str = "cbInlandWaterGlobal";
const PREFIX: &str = "cLava";
// mov ecx, size; call new; mov [rbp+30h], rax; mov rcx, rax; call the constructor; mov rsi, rax; jmp
const CREATE: (u64, &str) =
    (0x1_422b_5c3d, "b928030000 e8???????? 48894530 488bc8 e8???????? 488bf0 e9");
const CALLED: usize = 17; // where the call of the constructor stands in it
const BUFFER_AT: u64 = 0x70;
const MOST_STEPS: usize = 200_000; // it returns after 10,000 to 16,000
// lea rdx, the name; mov rcx, rax; call; vmovsd xmm2, [value]; vmovq r8, xmm2
const SPEED: (u64, &str) =
    (0x1_426a_e0d0, "41b814000000 488d15???????? 488bc8 e8???????? c5fb1015???????? c4c1f97ed0");
const SPEED_NAME: &[u8] = b"MAX_RIVER_FLOW_SPEED";
const WAVE_SPEED: (u64, &str) =
    (0x1_4251_6a5f, "c5f829b424e0010000 c5fa1035???????? c5f829bc24d0010000 c578298424c0010000");
const PIECES: (u64, &str) = (0x1_4251_390b, "83fb?? c5fa106c2430 c5fa1064247c 0f82"); // cmp ebx, 5

#[derive(Clone, Debug, PartialEq)]
pub struct Numbers {
    /// cLava...: one number, or three.
    pub fields: Vec<(String, Vec<f32>)>,
    /// MAX_RIVER_FLOW_SPEED.
    pub most_speed: f64,
    /// cIWWaveSpeed, and cIWWaveSize: the game loads one number for both.
    pub wave_speed: f64,
    /// Into how many a stretch between two points is cut.
    pub pieces: usize,
}

impl Numbers {
    /// Err: what was NOT FOUND.
    pub fn read(game: &Game) -> Result<Self, String> {
        let program = Program::open(&game.exe())?;
        let header = ShaderText::read(game, CONSTANTS)?;
        let (at, code) = program.located(SPEED.0, SPEED.1).ok_or("MAX_RIVER_FLOW_SPEED")?;
        let name = place(at, &code, 13, 13).and_then(|own| program.read(own, SPEED_NAME.len()));
        let speed =
            place(at, &code, 29, 29).and_then(|own| program.exactly(own)).map(f64::from_le_bytes);
        let most_speed =
            speed.filter(|_| name.as_deref() == Some(SPEED_NAME)).ok_or("MAX_RIVER_FLOW_SPEED")?;
        let [wave_speed] =
            loads(&program, WAVE_SPEED.0, WAVE_SPEED.1, [17]).ok_or("cIWWaveSpeed")?;
        let (_, code) =
            program.located(PIECES.0, PIECES.1).ok_or("the pieces of a lava stretch")?;
        Ok(Self {
            fields: fields(&program, &header)?,
            most_speed,
            wave_speed,
            pieces: usize::from(code[2]).max(1),
        })
    }

    /// The field *name*, when it is one number.
    pub fn of(&self, name: &str) -> Option<f64> {
        let own = self.fields.iter().find(|own| own.0 == name)?;
        (own.1.len() == 1).then(|| f64::from(own.1[0]))
    }
}

/// The name, the place in bytes and the count of numbers of every field of a buffer with that *body*.
fn layout(body: &str) -> Vec<(String, usize, usize)> {
    let (mut found, mut at) = (Vec::new(), 0_usize);
    for own in body.split(';') {
        let mut words = own.split_whitespace();
        let (Some(kind), Some(name)) = (words.next(), words.next()) else { continue };
        let count = match kind.strip_prefix("float") {
            Some("") => 1,
            Some(own) => own.parse().unwrap_or(0),
            None => 0,
        };
        if count == 0 {
            continue;
        }
        if at % 16 + 4 * count > 16 {
            at = at.next_multiple_of(16); // no field crosses 16 bytes
        }
        found.push((name.into(), at, count));
        at += 4 * count;
    }
    found
}

fn fields(program: &Program, header: &ShaderText) -> Result<Vec<(String, Vec<f32>)>, String> {
    let layout = layout(header.buffer(BUFFER)?);
    let mut memory = Memory::new(program);
    let buffer = constructed(program, &mut memory)? + BUFFER_AT;
    let mut found = Vec::new();
    for (name, at, count) in layout.into_iter().filter(|own| own.0.starts_with(PREFIX)) {
        let raw = memory.bytes(buffer + at as u64, 4 * count);
        let own: Vec<f32> = raw
            .as_chunks::<4>()
            .0
            .iter()
            .map(|own| float([own[0], own[1], own[2], own[3]]) as f32)
            .collect();
        if own.iter().any(|own| !own.is_finite()) {
            return Err(name);
        }
        found.push((name, own));
    }
    if found.iter().all(|own| own.1.iter().all(|&own| own == 0.0)) {
        return Err(format!("{BUFFER}: nothing was written"));
    }
    Ok(found)
}

/// Where the object lies after its constructor ran on memory of 0. Calls out of the scrambled code (make a texture,
/// register) get fresh memory for an answer: the numbers do not depend on them.
fn constructed(program: &Program, memory: &mut Memory) -> Result<u64, String> {
    const NAME: &str = "the constructor of MT_INLANDWATER";
    let (at, code) = program.located(CREATE.0, CREATE.1).ok_or(NAME)?;
    let constructor = place(at, &code, CALLED + 5, CALLED + 5).ok_or(NAME)?;
    let ordinary = program.first_code().ok_or(NAME)?;
    let this = memory.block();
    let mut processor = Processor::new(memory, constructor);
    processor.registers[RCX] = this;
    let mut before = constructor;
    while processor.address != RETURNED {
        if processor.steps > MOST_STEPS {
            return Err(format!("{NAME} does not return"));
        }
        if ordinary.contains(&processor.address) && !ordinary.contains(&before) {
            processor.registers[RAX] = processor.memory.block();
            processor.address = processor.pop();
            before = processor.address;
            continue;
        }
        before = processor.address;
        processor.step().map_err(|why| format!("{NAME}: {why}"))?;
    }
    Ok(this)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_field_crosses_sixteen_bytes() {
        let own = layout("float a; float3 b;\n float2 c; float4 d; int e;");
        let own: Vec<_> = own.iter().map(|own| (&own.0[..], own.1, own.2)).collect();
        assert_eq!(own, [("a", 0, 1), ("b", 4, 3), ("c", 16, 2), ("d", 32, 4)]);
    }
}
