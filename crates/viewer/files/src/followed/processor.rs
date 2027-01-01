//! The registers and the whole-number instructions.
use super::memory::Memory;
use super::numbers::{CF, Flags, ZF, mask, signed};
use super::{Done, RETURNED};

const STACK: u64 = 0x20_0000_0000;
pub(crate) const RAX: usize = 0;
pub(crate) const RCX: usize = 1;
const RDX: usize = 2;
const RSP: usize = 4;
const RBP: usize = 5;
const RSI: usize = 6;
pub(crate) const RDI: usize = 7;
const LONGEST: u64 = 1 << 20;

/// Where an operand is.
#[derive(Clone, Copy)]
pub(super) enum Place {
    Register(usize),
    Memory(u64),
}

pub(crate) struct Processor<'m, 'a> {
    pub(crate) memory: &'m mut Memory<'a>,
    pub(crate) registers: [u64; 16],
    pub(super) vectors: [[u8; 32]; 16],
    pub(super) flags: Flags,
    pub(crate) address: u64,
    pub(crate) steps: usize,
    // Of the instruction that is carried out:
    rex: u8,
    pub(super) rex_bits: [usize; 3], // r, x, b: 0 or 8
    segment: u64,
    pub(super) is_short: bool,
    pub(super) repeat: u8,
    reach: u64,
    pub(super) reg: usize,
    pub(super) place: Place,
}

impl<'m, 'a> Processor<'m, 'a> {
    /// About to call the function at *address*, which returns to `RETURNED`.
    pub(crate) fn new(memory: &'m mut Memory<'a>, address: u64) -> Self {
        let mut own = Self {
            memory,
            registers: [0; 16],
            vectors: [[0; 32]; 16],
            flags: Flags(0x202),
            address,
            steps: 0,
            rex: 0,
            rex_bits: [0; 3],
            segment: 0,
            is_short: false,
            repeat: 0,
            reach: u64::MAX,
            reg: 0,
            place: Place::Register(0),
        };
        own.registers[RSP] = STACK;
        own.push(RETURNED, 8);
        own
    }

    // -- operands ------------------------------------------------------
    pub(super) fn fetch(&mut self, size: usize) -> u64 {
        let value = self.memory.number(self.address, size);
        self.address = self.address.wrapping_add(size as u64);
        value
    }

    fn fetch_signed(&mut self, size: usize) -> u64 {
        signed(self.fetch(size), size) as u64
    }

    /// Read the byte that names the operands: `reg` and `place`. *behind*: how many bytes of the instruction follow it,
    /// which an address counts that is told from the next instruction.
    pub(super) fn operands(&mut self, behind: u64) {
        let byte = self.fetch(1) as usize;
        let [r, x, b] = self.rex_bits;
        let (kind, low) = (byte >> 6, byte & 7);
        self.reg = (byte >> 3 & 7) | r;
        if kind == 3 {
            self.place = Place::Register(low | b);
            return;
        }
        let mut place = if low == 4 {
            let own = self.fetch(1) as usize;
            let (index, base) = ((own >> 3 & 7) | x, own & 7);
            let far = if index == 4 { 0 } else { self.registers[index] << (own >> 6) };
            let from = if base == 5 && kind == 0 {
                self.fetch_signed(4)
            } else {
                self.registers[base | b]
            };
            far.wrapping_add(from)
        } else if low == 5 && kind == 0 {
            let far = self.fetch_signed(4);
            far.wrapping_add(self.address).wrapping_add(behind)
        } else {
            self.registers[low | b]
        };
        if kind > 0 {
            place = place.wrapping_add(self.fetch_signed(if kind == 1 { 1 } else { 4 }));
        }
        self.place = Place::Memory((place & self.reach).wrapping_add(self.segment));
    }

    /// Whether *number* means the second byte of one of the first four registers.
    fn is_upper(&self, number: usize, size: usize) -> bool {
        size == 1 && self.rex == 0 && (4..8).contains(&number)
    }

    fn register(&self, number: usize, size: usize) -> u64 {
        if self.is_upper(number, size) {
            return self.registers[number - 4] >> 8 & 0xff;
        }
        self.registers[number] & mask(size)
    }

    fn put_register(&mut self, number: usize, value: u64, size: usize) {
        if self.is_upper(number, size) {
            let own = &mut self.registers[number - 4];
            *own = *own & !0xff00 | (value & 0xff) << 8;
        } else {
            // Four bytes clear the rest, one and two leave it.
            let kept = if size < 4 { self.registers[number] & !mask(size) } else { 0 };
            self.registers[number] = kept | value & mask(size);
        }
    }

    pub(super) fn get(&mut self, size: usize) -> u64 {
        match self.place {
            Place::Register(own) => self.register(own, size),
            Place::Memory(at) => self.memory.number(at, size),
        }
    }

    pub(super) fn put(&mut self, value: u64, size: usize) {
        match self.place {
            Place::Register(own) => self.put_register(own, value, size),
            Place::Memory(at) => self.memory.keep(at, value, size),
        }
    }

    fn push(&mut self, value: u64, size: usize) {
        self.registers[RSP] = self.registers[RSP].wrapping_sub(size as u64);
        self.memory.keep(self.registers[RSP], value, size);
    }

    pub(crate) fn pop(&mut self) -> u64 {
        self.pop_of(8)
    }

    fn pop_of(&mut self, size: usize) -> u64 {
        let value = self.memory.number(self.registers[RSP], size);
        self.registers[RSP] = self.registers[RSP].wrapping_add(size as u64);
        value
    }

    /// A number in the instruction: at most four bytes, widened with its sign.
    fn immediate(&mut self, size: usize) -> u64 {
        self.fetch_signed(size.min(4)) & mask(size)
    }

    fn jump(&mut self, far: u64) {
        self.address = self.address.wrapping_add(far);
    }

    // -- one instruction -----------------------------------------------
    /// Carry out the instruction at `address`.
    pub(crate) fn step(&mut self) -> Done {
        let start = self.address;
        self.steps += 1;
        self.instruction().map_err(|why| {
            let code: String =
                self.memory.bytes(start, 12).iter().map(|own| format!("{own:02x}")).collect();
            format!("{start:#x}: {code} ({why})")
        })
    }

    fn instruction(&mut self) -> Done {
        (self.rex, self.rex_bits, self.segment) = (0, [0; 3], 0);
        (self.is_short, self.repeat, self.reach) = (false, 0, u64::MAX);
        let mut code = loop {
            match self.fetch(1) as u8 {
                0x66 => self.is_short = true,
                own @ (0xf2 | 0xf3) => self.repeat = own,
                0x67 => self.reach = u64::from(u32::MAX),
                0x65 => self.segment = self.memory.thread()?,
                0x2e | 0x36 | 0x3e | 0x26 | 0xf0 => {}
                own => break own,
            }
        };
        if code & 0xf0 == 0x40 {
            self.rex = code;
            self.rex_bits = [(code & 4) << 1, (code & 2) << 2, (code & 1) << 3].map(usize::from);
            code = self.fetch(1) as u8;
        }
        let size = match (self.rex & 8 != 0, self.is_short) {
            (true, _) => 8,
            (false, true) => 2,
            (false, false) => 4,
        };
        match code {
            0x0f => {
                let code = self.fetch(1) as u8;
                self.two_bytes(code, size)
            }
            0xc4 | 0xc5 => self.avx(code),
            _ => self.one_byte(code, size),
        }
    }

    fn one_byte(&mut self, code: u8, wide: usize) -> Done {
        // The lowest bit of most codes tells a byte from the wide size.
        let size = if code & 1 != 0 { wide } else { 1 };
        let own = usize::from(code & 7) | self.rex_bits[2];
        let single = if self.is_short { 2 } else { 8 };
        match code {
            0x00..=0x3f if code & 7 < 6 => self.sums(code, size),
            0x50..=0x57 => self.push(self.registers[own] & mask(single), single),
            0x58..=0x5f => {
                let value = self.pop_of(single);
                self.put_register(own, value, single);
            }
            0x63 => {
                self.operands(0);
                let value = signed(self.get(4), 4) as u64;
                self.put_register(self.reg, value, wide);
            }
            0x68 | 0x6a => {
                let value = self.fetch_signed(if code == 0x68 { 4 } else { 1 });
                self.push(value, 8);
            }
            0x69 | 0x6b => {
                let width = if code == 0x69 { wide.min(4) } else { 1 };
                self.operands(width as u64);
                let other = self.fetch_signed(width) & mask(wide);
                let value = self.get(wide);
                let value = self.flags.product(value, other, wide);
                self.put_register(self.reg, value, wide);
            }
            0x70..=0x7f => {
                let far = self.fetch_signed(1);
                if self.flags.meets(code & 15) {
                    self.jump(far);
                }
            }
            0x80 | 0x81 | 0x83 => {
                let width = if code == 0x81 { size.min(4) } else { 1 };
                self.operands(width as u64);
                let other = self.fetch_signed(width) & mask(size);
                let kind = self.reg as u8 & 7;
                let value = self.get(size);
                let value = self.flags.sum(kind, value, other, size);
                if kind != 7 {
                    self.put(value, size);
                }
            }
            0x84 | 0x85 => {
                self.operands(0);
                let value = self.get(size);
                self.flags.sum(4, value, self.register(self.reg, size), size);
            }
            0x86 | 0x87 => {
                self.operands(0);
                let (own, other) = (self.register(self.reg, size), self.get(size));
                self.put(own, size);
                self.put_register(self.reg, other, size);
            }
            0x88..=0x8b => {
                self.operands(0);
                if code & 2 != 0 {
                    let value = self.get(size);
                    self.put_register(self.reg, value, size);
                } else {
                    self.put(self.register(self.reg, size), size);
                }
            }
            0x8d => {
                self.segment = 0; // an address and no look at it
                self.operands(0);
                let Place::Memory(at) = self.place else {
                    return Err("the address of a register".into());
                };
                self.put_register(self.reg, at, wide);
            }
            0x8f => {
                let value = self.pop();
                self.operands(0);
                self.put(value, 8);
            }
            0x90..=0x97 if own > 0 => {
                let (first, other) = (self.register(RAX, wide), self.register(own, wide));
                self.put_register(RAX, other, wide);
                self.put_register(own, first, wide);
            }
            0x90 | 0xfc => {}
            0x98 => {
                let value = signed(self.register(RAX, wide / 2), wide / 2) as u64;
                self.put_register(RAX, value, wide);
            }
            0x99 => {
                let value = signed(self.register(RAX, wide), wide) >> 63;
                self.put_register(RDX, value as u64, wide);
            }
            0x9c => self.push(self.flags.0, 8),
            0x9d => self.flags = Flags(self.pop() & 0xfd5 | 0x202),
            0xa4 | 0xa5 | 0xaa | 0xab => self.strings(code, size)?,
            0xa8 | 0xa9 => {
                let other = self.immediate(size);
                self.flags.sum(4, self.register(RAX, size), other, size);
            }
            0xb0..=0xb7 => {
                let value = self.fetch(1);
                self.put_register(own, value, 1);
            }
            0xb8..=0xbf => {
                let value = self.fetch(wide);
                self.put_register(own, value, wide);
            }
            0xc0 | 0xc1 | 0xd0..=0xd3 => {
                self.operands(u64::from(code < 0xd0));
                let count = match code {
                    0xc0 | 0xc1 => self.fetch(1),
                    0xd0 | 0xd1 => 1,
                    _ => self.registers[RCX] & 0xff,
                };
                let value = self.get(size);
                let value = self.flags.shift(self.reg as u8 & 7, value, count as u32, size);
                self.put(value, size);
            }
            0xc2 | 0xc3 => {
                let more = if code == 0xc2 { self.fetch(2) } else { 0 };
                self.address = self.pop();
                self.registers[RSP] = self.registers[RSP].wrapping_add(more);
            }
            0xc6 | 0xc7 => {
                self.operands(size.min(4) as u64);
                let value = self.immediate(size);
                self.put(value, size);
            }
            0xc9 => {
                self.registers[RSP] = self.registers[RBP];
                self.registers[RBP] = self.pop();
            }
            0xe8 => {
                let far = self.fetch_signed(4);
                self.push(self.address, 8);
                self.jump(far);
            }
            0xe9 | 0xeb => {
                let far = self.fetch_signed(if code == 0xe9 { 4 } else { 1 });
                self.jump(far);
            }
            0xf5 => self.flags.put(CF, !self.flags.has(CF)),
            0xf8 | 0xf9 => self.flags.put(CF, code == 0xf9),
            0xf6 | 0xf7 => self.products(size)?,
            0xfe | 0xff => self.steps_and_calls(code, size)?,
            _ => return Err("a form of one byte".into()),
        }
        Ok(())
    }

    /// The eight sums between registers, memory and a number.
    fn sums(&mut self, code: u8, size: usize) {
        let kind = code >> 3;
        if code & 7 > 3 {
            let other = self.immediate(size);
            let value = self.flags.sum(kind, self.register(RAX, size), other, size);
            if kind != 7 {
                self.put_register(RAX, value, size);
            }
            return;
        }
        self.operands(0);
        let (own, other) = (self.register(self.reg, size), self.get(size));
        let is_into_register = code & 2 != 0;
        let [a, b] = if is_into_register { [own, other] } else { [other, own] };
        let value = self.flags.sum(kind, a, b, size);
        match (kind, is_into_register) {
            (7, _) => {}
            (_, true) => self.put_register(self.reg, value, size),
            (_, false) => self.put(value, size),
        }
    }

    /// MOVS and STOS, with what repeats them.
    fn strings(&mut self, code: u8, size: usize) -> Done {
        let count = if self.repeat > 0 { self.registers[RCX] } else { 1 };
        if count > LONGEST {
            return Err("a long run over memory".into());
        }
        for _ in 0..count {
            let is_copy = code < 0xa8;
            let value = match is_copy {
                true => self.memory.number(self.registers[RSI], size),
                false => self.register(RAX, size),
            };
            self.memory.keep(self.registers[RDI], value, size);
            self.registers[RDI] = self.registers[RDI].wrapping_add(size as u64);
            if is_copy {
                self.registers[RSI] = self.registers[RSI].wrapping_add(size as u64);
            }
        }
        if self.repeat > 0 {
            self.registers[RCX] = 0;
        }
        Ok(())
    }

    /// TEST NOT NEG MUL IMUL DIV IDIV.
    fn products(&mut self, size: usize) -> Done {
        let at = self.address;
        self.operands(0);
        let kind = self.reg & 7;
        if kind < 2 {
            self.address = at;
            self.operands(size.min(4) as u64);
            let value = self.get(size);
            let other = self.immediate(size);
            self.flags.sum(4, value, other, size);
            return Ok(());
        }
        let (value, bits) = (self.get(size), 8 * size as u32);
        match kind {
            2 => {
                self.put(!value, size);
                return Ok(());
            }
            3 => {
                let value = self.flags.sum(5, 0, value, size);
                self.put(value, size);
                return Ok(());
            }
            _ if size == 1 => return Err("a product or share of bytes".into()),
            _ => {}
        }
        let own = self.register(RAX, size);
        let signs = |own| i128::from(signed(own, size));
        let (low, high) = match kind {
            4 => {
                let whole = u128::from(own) * u128::from(value);
                self.flags.lost(whole >> bits != 0);
                (whole as u64, (whole >> bits) as u64)
            }
            5 => {
                let whole = signs(own) * signs(value);
                self.flags.lost(whole != signs(whole as u64));
                (whole as u64, (whole >> bits) as u64)
            }
            _ if value == 0 => return Err("a share of 0".into()),
            6 => {
                let whole = u128::from(self.register(RDX, size)) << bits | u128::from(own);
                let value = u128::from(value);
                ((whole / value) as u64, (whole % value) as u64)
            }
            _ => {
                let whole = signs(self.register(RDX, size)) << bits | i128::from(own);
                (whole.wrapping_div(signs(value)) as u64, whole.wrapping_rem(signs(value)) as u64)
            }
        };
        self.put_register(RAX, low, size);
        self.put_register(RDX, high, size);
        Ok(())
    }

    /// INC DEC CALL JMP PUSH.
    fn steps_and_calls(&mut self, code: u8, size: usize) -> Done {
        self.operands(0);
        match (self.reg & 7, code) {
            (kind @ (0 | 1), _) => {
                let carry = self.flags.has(CF);
                let value = self.get(size);
                let value = self.flags.sum(if kind == 0 { 0 } else { 5 }, value, 1, size);
                self.flags.put(CF, carry);
                self.put(value, size);
            }
            (2, 0xff) => {
                let target = self.get(8);
                self.push(self.address, 8);
                self.address = target;
            }
            (4, 0xff) => self.address = self.get(8),
            (6, 0xff) => {
                let value = self.get(8);
                self.push(value, 8);
            }
            _ => return Err("a form of FF".into()),
        }
        Ok(())
    }

    fn two_bytes(&mut self, code: u8, wide: usize) -> Done {
        let size = if code & 1 != 0 { wide } else { 1 };
        match code {
            0x0d | 0x18 | 0x1e | 0x1f => self.operands(0),
            0x40..=0x4f => {
                self.operands(0);
                let value = self.get(wide);
                let is_met = self.flags.meets(code & 15);
                let value = if is_met { value } else { self.register(self.reg, wide) };
                self.put_register(self.reg, value, wide);
            }
            0x80..=0x8f => {
                let far = self.fetch_signed(4);
                if self.flags.meets(code & 15) {
                    self.jump(far);
                }
            }
            0x90..=0x9f => {
                self.operands(0);
                self.put(u64::from(self.flags.meets(code & 15)), 1);
            }
            0xa3 | 0xab | 0xb3 | 0xbb | 0xba => self.bits(code, wide)?,
            0xa4 | 0xac | 0xa5 | 0xad => {
                let is_told = code & 1 == 0;
                self.operands(u64::from(is_told));
                let count = if is_told { self.fetch(1) } else { self.registers[RCX] & 0xff };
                let both = [self.get(wide), self.register(self.reg, wide)];
                if let Some(value) = self.flags.double(code < 0xa8, both, count as u32, wide)? {
                    self.put(value, wide);
                }
            }
            0xaf => {
                self.operands(0);
                let other = self.get(wide);
                let value = self.flags.product(self.register(self.reg, wide), other, wide);
                self.put_register(self.reg, value, wide);
            }
            0xb0 | 0xb1 => {
                self.operands(0);
                let found = self.get(size);
                self.flags.sum(7, self.register(RAX, size), found, size);
                if self.flags.has(ZF) {
                    self.put(self.register(self.reg, size), size);
                } else {
                    self.put_register(RAX, found, size);
                }
            }
            0xb6 | 0xb7 | 0xbe | 0xbf => {
                self.operands(0);
                let width = if code & 1 != 0 { 2 } else { 1 };
                let value = self.get(width);
                let value = if code > 0xb7 { signed(value, width) as u64 } else { value };
                self.put_register(self.reg, value, wide);
            }
            0xc0 | 0xc1 => {
                self.operands(0);
                let (own, other) = (self.register(self.reg, size), self.get(size));
                let total = self.flags.sum(0, other, own, size);
                self.put_register(self.reg, other, size);
                self.put(total, size);
            }
            0xc8..=0xcf if wide != 2 => {
                let number = usize::from(code & 7) | self.rex_bits[2];
                let value = self.register(number, wide).swap_bytes() >> (64 - 8 * wide);
                self.put_register(number, value, wide);
            }
            _ => return self.vector(code, None, wide == 8),
        }
        Ok(())
    }

    /// BT BTS BTR BTC.
    fn bits(&mut self, code: u8, size: usize) -> Done {
        let is_told = code == 0xba;
        self.operands(u64::from(is_told));
        let count = 8 * size as u64;
        let (kind, bit) = if is_told {
            if self.reg & 7 < 4 {
                return Err("a form of a look at a bit".into());
            }
            (self.reg & 3, self.fetch(1))
        } else {
            let bit = self.register(self.reg, size);
            if matches!(self.place, Place::Memory(_)) && bit >= count {
                return Err("a look at a bit outside its operand".into());
            }
            (usize::from(code >> 3 & 3), bit)
        };
        let one = 1 << (bit % count);
        let value = self.get(size);
        self.flags.put(CF, value & one != 0);
        match kind {
            0 => {}
            1 => self.put(value | one, size),
            2 => self.put(value & !one, size),
            _ => self.put(value ^ one, size),
        }
        Ok(())
    }
}
