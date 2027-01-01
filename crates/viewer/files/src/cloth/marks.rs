//! What the first colour of a vertex of cloth says, each game's own bits: `Marks::of`.
//!
//! The loader of a sheet makes a word of flags of each vertex. Anno 1800: 0x141c7eb30 to 0x141c7ebbf in 0x141c7ea10, which reads the
//! mesh once for all pieces that show it. Anno 117: 0x14230ac23 to 0x14230acbf. Of the colour's bytes b0 to b3:
//!
//! - b0, b1 and b2 all 255: a pin, a vertex that stays where its object has it;
//! - else b2 = 255: that side of a rope's ribbon that goes onto the other; b2 of 126 to 129: the side that stays;
//! - else (b1 >> 1) & 0x7ffffff8: the group. An edge whose ends are of groups one apart has a pin in its middle (0x141c7f286 to
//!   0x141c7f2a1; 0x14230b315 to 0x14230b336: |(a >> 3 & 15) - (b >> 3 & 15)| = 1);
//! - else b0 >= 128: a pin;
//! - b3 << 7, always: the damage of the object that frees the pin (`Tears`).
//!
//! The splitting of long edges (`TessellateEdges`, 0x141c7c330; 0x142308980) ends at `room` vertices.
//!
//! We use it in `rust/cloth/src/mesh.rs`: one sees which edge of a sail, a flag or an awning is held and where it tears.
//! Found again by the bytes below, of which each is in the exe of its game once.
use crate::program::Program;

/// Above 127 the sign of a byte is set: `test cl, cl; jns`.
const SIGN: u8 = 0x80;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marks {
    /// A byte that is this says: all.
    pub full: u8,
    /// The first third byte of the side of a ribbon that stays, and how many more there are.
    pub stays: [u8; 2],
    /// The bits of the flags: a pin, and the sides of a ribbon.
    pub pin: u32,
    pub keep: u32,
    pub merge: u32,
    /// Which bits of half the second byte are the group; how far up it stands, which bits of it count then, and how far
    /// apart two groups are that have a pin between them.
    pub group: u32,
    pub up: u32,
    pub counted: u32,
    pub apart: u32,
    /// How far up the damage stands.
    pub tears: u32,
    /// The most vertices that a sheet has when its edges are split near the camera: then no more are (`refine.rs`).
    pub room: usize,
}

impl Marks {
    pub(super) fn read_1800(program: &Program) -> Option<Self> {
        let code = "3cff75133ad075083ac8750432d2eb1242830c87??eb0b2c??3c??770542830c87??0fb6c2d1e825????????42090487\
                    468b0c8784c979084183c9??46890c87";
        let groups = "8b0493c1e80383e00f418b0c88418b148bc1ea0383e20f2bc29933c22bc283f801750e";
        Self::read(
            program,
            (0x1_41C7_EB4C, code, [20, 24, 26, 33, 40, 59]),
            (0x1_41C7_F283, groups, [5, 8, 32]),
            (0x1_41C7_EBB5, 0x1_41C7_C5A0, "44386319"),
        )
    }

    pub(super) fn read_117(program: &Program) -> Option<Self> {
        let code = "3cff75253ad0751a3ac8751632c00fb6c0d1e825f8ffff7f42090487468b0c87eb2842830c87??eb0b2c??3c??7705\
                    42830c87??0fb6c2d1e825????????42090487468b0c8784c979084183c9??46890c87";
        let groups = "c1e8034183e00f418bc28b0c82418b148bc1ea0383e20f412bd08bc2f7d80f48c283f801";
        Self::read(
            program,
            (0x1_4230_AC3C, code, [38, 42, 44, 51, 58, 77]),
            (0x1_4230_B315, groups, [2, 6, 35]),
            (0x1_4230_ACB7, 0x1_4230_8980, "807b1900"),
        )
    }

    /// Where the bytes of the numbers are in the instructions there: ribbon's side, first, more, other side, group, pin; and
    /// shift, mask, difference. *damage*: where that is put into the flags. *split*: where the splitting
    /// of edges ends, and the instruction behind that.
    fn read(
        program: &Program,
        (address, code, at): (u64, &str, [usize; 6]),
        (then, groups, [up, counted, apart]): (u64, &str, [usize; 3]),
        (damage, split, ends): (u64, u64, &str),
    ) -> Option<Self> {
        let (_, found) = program.located(address, code)?;
        let (_, groups) = program.located(then, groups)?;
        let [merge, first, more, keep, group, pin] = at;
        let group = u32::from_le_bytes(found.get(group..group + 4)?.try_into().ok()?);
        // shl r10d, 7; inc r11d; or r10d, r9d; mov [rdi + r8 * 4], r10d
        let (_, tears) = program.located(damage, "41c1e2??41ffc3450bd146891487")?;
        // mov rax, [rsi + 28h]; mov ecx, [rax]; cmp ecx, room; jae
        let code = format!("488b46288b0881f9????????0f83????????488b5e50{ends}");
        let (_, room) = program.located(split, &code)?;
        let room = u32::from_le_bytes(room[8..12].try_into().ok()?);
        Some(Self {
            full: found[1],
            stays: [found[first], found[more]],
            pin: found[pin].into(),
            keep: found[keep].into(),
            merge: found[merge].into(),
            group,
            up: groups[up].into(),
            counted: groups[counted].into(),
            apart: groups[apart].into(),
            tears: tears[3].into(),
            room: room as usize,
        })
    }

    /// The flags of a vertex of that colour.
    pub fn of(&self, [b0, b1, b2, b3]: [u8; 4]) -> u32 {
        let mut found = u32::from(b3) << self.tears;
        if [b0, b1, b2] == [self.full; 3] {
            return found | self.pin;
        }
        let [first, more] = self.stays;
        if b2 == self.full {
            found |= self.merge;
        } else if b2.wrapping_sub(first) <= more {
            found |= self.keep;
        }
        if b0 >= SIGN {
            found |= self.pin;
        }
        found | u32::from(b1 >> 1) & self.group
    }

    /// The bits of the group, and those of the damage.
    pub fn fields(&self) -> [u32; 2] {
        [u32::from(u8::MAX >> 1) & self.group, u32::from(u8::MAX) << self.tears]
    }

    /// The damage of an object that frees a pin with those *flags*.
    pub fn stands(&self, flags: u32) -> u8 {
        (flags >> self.tears) as u8
    }

    /// Whether the middle of an edge is a pin whose ends have those flags.
    pub fn is_pinned_between(&self, one: u32, other: u32) -> bool {
        let group = |own: u32| own >> self.up & self.counted;
        group(one).abs_diff(group(other)) == self.apart
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOTH: Marks = Marks {
        full: 255,
        stays: [126, 3],
        pin: 1,
        keep: 2,
        merge: 4,
        group: 0x7fff_fff8,
        up: 3,
        counted: 15,
        apart: 1,
        tears: 7,
        room: 0xffff,
    };

    #[test]
    fn a_colour_says_what_holds_a_vertex() {
        let of = |own| BOTH.of(own);
        assert_eq!([of([255; 4]), of([0; 4]), of([128, 0, 0, 0])], [1 | 0x7f80, 0, 1]);
        assert_eq!(
            [of([0, 0, 255, 0]), of([0, 0, 126, 0]), of([0, 0, 129, 0]), of([0, 0, 130, 0])],
            [4, 2, 2, 0]
        );
        assert_eq!([of([0, 255, 0, 0]), of([0, 16, 0, 1])], [0x78, 8 | 0x80]);
        assert_eq!((BOTH.fields(), BOTH.stands(of([255, 255, 255, 9]))), ([0x78, 0x7f80], 9));
        assert!(BOTH.is_pinned_between(8, 0x10) && !BOTH.is_pinned_between(8, 0x18));
    }

    fn read_in(folder: &str, read: impl Fn(&Program) -> Option<Marks>) {
        let folder = std::path::PathBuf::from(std::env::var(folder).unwrap());
        let game = crate::game::Game::open(&folder).unwrap();
        assert_eq!(read(&Program::open(&game.exe()).unwrap()), Some(BOTH));
    }

    #[test]
    #[ignore = "needs the installed Anno 1800: ANNO_1800"]
    fn anno_1800_says_so() {
        read_in("ANNO_1800", Marks::read_1800);
    }

    #[test]
    #[ignore = "needs the installed Anno 117: ANNO_117"]
    fn anno_117_says_so() {
        read_in("ANNO_117", Marks::read_117);
    }
}
