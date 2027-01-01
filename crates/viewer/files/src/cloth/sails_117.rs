//! What a RENDERFLAG_TRANSFORM does to a cloth of Anno 117: a sail that is taken in, or one that blows by itself.
//!
//! PROVEN in Anno117.exe (addresses of the analysed build). While its Conditions hold, the step (0x1424c8b70) adds its
//! `Flags` to the draw flags of the entry, and a FILE hands its own on to all that it places (0x14232b720). One bit
//! takes the sail in (0x14231b67d): in two seconds it shrinks to the line between its two marked corners (0x142319ba0,
//! 0x14231aaf0), and then it is no longer drawn; a cloth without such a line stays as it is. The marks are the first
//! two vertices with a bit up in the first byte of their colour (0x142309b5e). The other bit (0x14231b791) lets a cloth
//! with AllowLocalWind blow along its LocalWindDirection. No shipped sequence changes the bits while it runs; another
//! sequence does, and then one sees the two seconds (`furling_117`).
use crate::program::Program;
use crate::rdm;

pub const STEP: &str = "RENDERFLAG_TRANSFORM";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bits {
    /// Of the draw flags.
    pub taken_in: u32,
    pub own_wind: u32,
    /// Of the first byte of a vertex's colour.
    pub(super) mark: u8,
}

impl Bits {
    /// None: NOT FOUND; then sails hang out and blow in the weather.
    pub fn read(program: &Program) -> Option<Self> {
        let (_, taken) = program.located(0x1_4231_C7AD, "8b5638c1ea??80e201807e28??76??32d2")?;
        let own = "8b5638c5fa104e24448b4644c1e2??410fbaf01fc5fb1183d0000000c5f810460c8983d80000008b830801000033d081e2\
                   ????????";
        let (_, own) = program.located(0x1_4231_C8C1, own)?;
        let bit = u32::from_le_bytes(own.get(49..53)?.try_into().ok()?);
        let (_, mark) = program.located(0x1_4230_AC8E, "f6c1??74??83fe0273??488d0c76ffc6")?;
        Some(Self {
            taken_in: 1_u32.checked_shl(taken[5].into())?,
            own_wind: bit.checked_shr(own[14].into())?,
            mark: mark[2],
        })
    }

    /// Whether a taken-in cloth of that *mesh* is gone: two of its vertices that lie apart are marked.
    pub fn has_line(&self, mesh: &rdm::Model) -> bool {
        self.line(mesh).is_some()
    }

    /// Those two.
    pub fn line(&self, mesh: &rdm::Model) -> Option<[[f32; 3]; 2]> {
        let mesh = mesh.meshes.first()?;
        let marked = mesh.colors.iter().zip(&mesh.positions).filter(|own| own.0[0] & self.mark != 0);
        let ends: Vec<_> = marked.map(|own| *own.1).take(2).collect();
        <[[f32; 3]; 2]>::try_from(ends).ok().filter(|[one, other]| one != other)
    }
}
