//! The compressed pictures of both games as they are shipped, with every size that the file
//! has: the twin of app/dds_mips.py.

const HEADER: usize = 128;
const FURTHER_HEADER: usize = 20; // with "DX10"
const HAS_FOURCC: u32 = 0x4;
const CUBE_OR_VOLUME: u32 = 0x200 | 0x20_0000;
const FLAT: u32 = 3;
const CUBE: u32 = 0x4;
const MOST_LEVELS: u32 = 16;

/// The block formats: DXGI number, name in older files, bytes of a block, format of OpenGL.
/// A picture whose colours are sRGB has a format of its own.
#[rustfmt::skip]
const FORMATS: [(u32, &[[u8; 4]], usize, u32); 10] = [
    (71, &[*b"DXT1"], 8, 0x83F1),           // BC1
    (72, &[], 8, 0x8C4D),                   // BC1, sRGB
    (74, &[*b"DXT3"], 16, 0x83F2),          // BC2
    (75, &[], 16, 0x8C4E),
    (77, &[*b"DXT5"], 16, 0x83F3),          // BC3
    (78, &[], 16, 0x8C4F),
    (80, &[*b"BC4U", *b"ATI1"], 8, 0x8DBB), // BC4
    (83, &[*b"BC5U", *b"ATI2"], 16, 0x8DBD), // BC5
    (98, &[], 16, 0x8E8C),                  // BC7
    (99, &[], 16, 0x8E8D),
];

#[derive(Debug, PartialEq)]
pub struct Dds<'a> {
    pub format: u32,
    /// Across, down and the blocks of every size, the largest first.
    pub levels: Vec<(u32, u32, &'a [u8])>,
}

impl<'a> Dds<'a> {
    /// None for what is damaged, no flat picture, or in no block format.
    pub fn read(file: &'a [u8]) -> Option<Self> {
        let number = |at: usize| Some(u32::from_le_bytes(file.get(at..at + 4)?.try_into().ok()?));
        if !file.starts_with(b"DDS ") || number(4)? != 124 || file.len() < HEADER {
            return None;
        }
        let (down, across) = (number(12)?, number(16)?);
        let count = number(28)?.max(1);
        if number(80)? & HAS_FOURCC == 0 || number(112)? & CUBE_OR_VOLUME != 0 {
            return None;
        }
        // Both games refuse a picture that is no whole number of blocks.
        if across == 0 || down == 0 || across % 4 != 0 || down % 4 != 0 || count > MOST_LEVELS {
            return None;
        }
        let name = file.get(84..88)?;
        let (mut at, format) = if name == b"DX10" {
            let [dxgi, dimension, misc, pictures] =
                [number(HEADER)?, number(HEADER + 4)?, number(HEADER + 8)?, number(HEADER + 12)?];
            if dimension != FLAT || misc & CUBE != 0 || pictures > 1 {
                return None;
            }
            (HEADER + FURTHER_HEADER, FORMATS.iter().find(|own| own.0 == dxgi)?)
        } else {
            (HEADER, FORMATS.iter().find(|own| own.1.iter().any(|known| known == name))?)
        };
        let mut levels = Vec::with_capacity(count as usize);
        let (mut width, mut height) = (across, down);
        for _ in 0..count {
            let blocks = u64::from(width.div_ceil(4)) * u64::from(height.div_ceil(4));
            let end = at.checked_add(usize::try_from(blocks).ok()?.checked_mul(format.2)?)?;
            levels.push((width, height, file.get(at..end)?));
            at = end;
            (width, height) = ((width / 2).max(1), (height / 2).max(1));
        }
        Some(Self { format: format.3, levels })
    }

    /// Whether the sizes go down to one pixel.
    pub fn complete(&self) -> bool {
        self.levels.last().is_some_and(|&(across, down, _)| across == 1 && down == 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &[u8; 4], across: u32, down: u32, levels: u32, bytes: usize) -> Vec<u8> {
        let mut found = vec![0; HEADER + bytes];
        found[..4].copy_from_slice(b"DDS ");
        for (at, value) in [(4, 124), (12, down), (16, across), (28, levels), (80, HAS_FOURCC)] {
            found[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        found[84..88].copy_from_slice(name);
        found
    }

    #[test]
    fn every_size_has_its_blocks() {
        let own = file(b"DXT5", 8, 4, 4, 16 * (2 + 1 + 1 + 1));
        let found = Dds::read(&own).unwrap();
        let sizes: Vec<_> = found.levels.iter().map(|own| (own.0, own.1, own.2.len())).collect();
        assert_eq!(sizes, [(8, 4, 32), (4, 2, 16), (2, 1, 16), (1, 1, 16)]);
        assert_eq!((found.format, found.complete()), (0x83F3, true));
        assert!(!Dds::read(&file(b"DXT5", 8, 4, 2, 48)).unwrap().complete());
    }

    #[test]
    fn what_is_damaged_is_refused() {
        assert_eq!(Dds::read(&file(b"DXT5", 8, 4, 4, 79)), None);
        assert_eq!(Dds::read(&file(b"DXT1", 6, 4, 1, 800)), None);
        assert_eq!(Dds::read(&file(b"none", 4, 4, 1, 800)), None);
        assert_eq!(Dds::read(&file(b"DX10", 4, 4, 1, 4)), None);
        assert_eq!(Dds::read(b"DDS "), None);
    }
}
