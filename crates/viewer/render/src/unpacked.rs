//! A small copy of a shipped picture as plain pixels, for what asks for its colours.
use anno_files::bc7;

use crate::dds::Dds;

const SIDE: usize = 4; // of a block
/// How a picture begins that no game shipped: then across and down, and its pixels.
const PLAIN: &[u8; 4] = b"RGBA";

/// Such a picture, for all that takes files of the games. The pixels: red, green, blue, alpha.
pub fn as_file(across: u32, down: u32, pixels: &[u8]) -> Vec<u8> {
    [&PLAIN[..], &across.to_le_bytes()[..], &down.to_le_bytes(), pixels].concat()
}

/// Across, down and the pixels of what `as_file` made.
pub fn plain(file: &[u8]) -> Option<(u32, u32, &[u8])> {
    let (own, pixels) = file.strip_prefix(PLAIN)?.split_at_checked(8)?;
    let [across, down] = [&own[..4], &own[4..]]
        .map(|own| own.iter().rev().fold(0, |all, &own| all << 8 | u32::from(own)));
    let size = u64::from(across) * u64::from(down) * 4;
    (size > 0 && size == pixels.len() as u64).then_some((across, down, pixels))
}

/// A shipped .dds of plain pixels, 32 bits each, as the palettes of Anno 117 are: across, down and
/// the largest size as red, green, blue, alpha. None: it is something else.
pub fn loose(file: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    const COLORS: u32 = 0x40; // DDPF_RGB
    const HEADER: usize = 128;
    let number = |at: usize| Some(u32::from_le_bytes(file.get(at..at + 4)?.try_into().ok()?));
    let is_flat = file.starts_with(b"DDS ") && number(112)? & 0x20_FE00 == 0;
    if !is_flat || number(80)? & COLORS == 0 || number(88)? != 32 {
        return None;
    }
    let (across, down) = (number(16)?, number(12)?);
    let size = usize::try_from(u64::from(across) * u64::from(down) * 4).ok()?;
    let own = file.get(HEADER..HEADER.checked_add(size)?).filter(|own| !own.is_empty())?;
    // Which byte of a pixel has red, green, blue and alpha.
    let byte = |mask: u32| (0..4).find(|at| mask == 0xFF << (8 * at));
    let [red, green, blue] = [byte(number(92)?)?, byte(number(96)?)?, byte(number(100)?)?];
    let alpha = byte(number(104)?);
    let pixels = own
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|own| [own[red], own[green], own[blue], alpha.map_or(255, |at| own[at])]);
    Some((across, down, pixels.collect()))
}

/// A shipped .dds with two bytes a pixel, as the areas of Anno 117's smooth edges are: across, down
/// and the largest size as red, green, 0, 255. None: it is something else.
pub fn pairs(file: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    const TWO_BYTES: u32 = 49; // DXGI_FORMAT_R8G8_UNORM
    const HEADER: usize = 148;
    let number = |at: usize| Some(u32::from_le_bytes(file.get(at..at + 4)?.try_into().ok()?));
    if !file.starts_with(b"DDS ") || file.get(84..88)? != b"DX10" || number(128)? != TWO_BYTES {
        return None;
    }
    let (across, down) = (number(16)?, number(12)?);
    let size = usize::try_from(u64::from(across) * u64::from(down) * 2).ok()?;
    let own = file.get(HEADER..HEADER.checked_add(size)?).filter(|own| !own.is_empty())?;
    let pixels = own.as_chunks::<2>().0.iter().flat_map(|own| [own[0], own[1], 0, 255]);
    Some((across, down, pixels.collect()))
}

/// The sizes of a shipped .dds of four half floats a pixel, the largest first: across, down and the pixels. The waves of
/// Anno 1800's world map are one; below 0 they lean the other way. None: it is something else, or damaged.
pub fn halves(file: &[u8]) -> Option<Vec<(u32, u32, &[u8])>> {
    const HALF_FLOATS: u32 = 113; // D3DFMT_A16B16G16R16F
    const FOURCC: u32 = 0x4;
    const CUBE_OR_VOLUME: u32 = 0x20_FE00;
    const HEADER: usize = 128;
    let number = |at: usize| Some(u32::from_le_bytes(file.get(at..at + 4)?.try_into().ok()?));
    let is_flat = file.starts_with(b"DDS ") && number(112)? & CUBE_OR_VOLUME == 0;
    if !is_flat || number(80)? & FOURCC == 0 || number(84)? != HALF_FLOATS {
        return None;
    }
    let (mut across, mut down, mut at) = (number(16)?, number(12)?, HEADER);
    let most = across.max(down).checked_ilog2()? + 1;
    let mut levels = Vec::new();
    for _ in 0..number(28)?.clamp(1, most) {
        let size = u64::from(across) * u64::from(down) * 8;
        let end = at.checked_add(usize::try_from(size).ok()?)?;
        levels.push((across, down, file.get(at..end).filter(|own| !own.is_empty())?));
        at = end;
        (across, down) = ((across / 2).max(1), (down / 2).max(1));
    }
    Some(levels)
}

pub struct Pixels {
    pub across: usize,
    pub down: usize,
    /// Red, green, blue and alpha as they are stored.
    pub own: Vec<[u8; 4]>,
}

impl Pixels {
    /// The largest shipped size of at most *most* pixels a side, else the smallest one made
    /// smaller. None: it is no picture of colours that is known here (BC1, BC2, BC3, BC7).
    pub fn read(file: &[u8], most: u32) -> Option<Self> {
        if let Some((across, down, pixels)) = plain(file) {
            let own = pixels.as_chunks::<4>().0.to_vec();
            let own = Self { across: across as usize, down: down as usize, own };
            return Some(own.smaller(most as usize));
        }
        if let Some((across, down, pixels)) = loose(file) {
            let own = pixels.as_chunks::<4>().0.to_vec();
            let own = Self { across: across as usize, down: down as usize, own };
            return Some(own.smaller(most as usize));
        }
        let dds = Dds::read(file)?;
        let fits = |own: &&(u32, u32, &[u8])| own.0 <= most && own.1 <= most;
        let &(across, down, blocks) = dds.levels.iter().find(fits).or(dds.levels.last())?;
        let (across, down) = (across as usize, down as usize);
        let own = match dds.format {
            0x8E8C | 0x8E8D => {
                let mut found = vec![0; across * down * 4];
                bc7::unpack(blocks, across, &mut found)?;
                found.as_chunks::<4>().0.to_vec()
            }
            0x83F1 | 0x8C4D => unpack(blocks, across, down, 8, |own| colors(own, true))?,
            0x83F2 | 0x8C4E => unpack(blocks, across, down, 16, |own| {
                let alpha = u64::from_le_bytes(own[..8].try_into().unwrap_or_default());
                with(colors(&own[8..], false), |at| ((alpha >> (4 * at)) & 15) as u8 * 17)
            })?,
            0x83F3 | 0x8C4F => unpack(blocks, across, down, 16, |own| {
                with(colors(&own[8..], false), |at| blended(own, at))
            })?,
            _ => return None,
        };
        Some(Self { across, down, own }.smaller(most as usize))
    }

    /// The same, and those of one and of two numbers a pixel too, in red and green (BC4, BC5), as heights are.
    pub fn read_all(file: &[u8], most: u32) -> Option<Self> {
        if let Some(own) = Self::read(file, most) {
            return Some(own);
        }
        let dds = Dds::read(file)?;
        let fits = |own: &&(u32, u32, &[u8])| own.0 <= most && own.1 <= most;
        let &(across, down, blocks) = dds.levels.iter().find(fits).or(dds.levels.last())?;
        let (across, down) = (across as usize, down as usize);
        let block = |of: &dyn Fn(usize) -> [u8; 2]| {
            std::array::from_fn(|at| {
                let [red, green] = of(at);
                [red, green, 0, 255]
            })
        };
        let own = match dds.format {
            0x8DBB => unpack(blocks, across, down, 8, |own| block(&|at| [blended(own, at), 0]))?,
            0x8DBD => unpack(blocks, across, down, 16, |own| {
                block(&|at| [blended(own, at), blended(&own[8..], at)])
            })?,
            _ => return None,
        };
        Some(Self { across, down, own }.smaller(most as usize))
    }

    /// Its colours from 0 to 1 at that place, between its pixels; it goes on on all sides.
    pub fn between(&self, u: f64, v: f64) -> [f64; 4] {
        let [x, y] = [u * self.across as f64 - 0.5, v * self.down as f64 - 0.5];
        let ([left, top], [right, low]) = ([x.floor(), y.floor()], [x - x.floor(), y - y.floor()]);
        // The two beside each other, the second past the last one is the first again.
        let two = |own: f64, side: usize| {
            let first = (own as i64).rem_euclid(side as i64) as usize;
            [first, if first + 1 == side { 0 } else { first + 1 }]
        };
        let ([x, right_x], [y, low_y]) = (two(left, self.across), two(top, self.down));
        let pixel =
            |x: usize, y: usize| self.own[y * self.across + x].map(|own| f64::from(own) / 255.0);
        let [a, b, c, d] = [pixel(x, y), pixel(right_x, y), pixel(x, low_y), pixel(right_x, low_y)];
        std::array::from_fn(|at| {
            let [above, below] = [a[at] + (b[at] - a[at]) * right, c[at] + (d[at] - c[at]) * right];
            above + (below - above) * low
        })
    }

    /// The means of squares of it.
    pub fn smaller(self, most: usize) -> Self {
        let step = self.across.max(self.down).div_ceil(most);
        if step <= 1 {
            return self;
        }
        let (across, down) = ((self.across / step).max(1), (self.down / step).max(1));
        let mean = |at: usize| {
            let (x, y) = (at % across * step, at / across * step);
            let (mut sum, mut count) = ([0_u32; 4], 0);
            for row in y..(y + step).min(self.down) {
                for own in &self.own[row * self.across..][x..(x + step).min(self.across)] {
                    sum = std::array::from_fn(|part| sum[part] + u32::from(own[part]));
                    count += 1;
                }
            }
            sum.map(|sum| (sum / count) as u8)
        };
        Self { across, down, own: (0..across * down).map(mean).collect() }
    }

    /// The pixel at a place of the texture, which goes on past its edges.
    pub fn at(&self, [u, v]: [f64; 2]) -> [u8; 4] {
        let on = |at: f64, side: usize| (((at - at.floor()) * side as f64) as usize).min(side - 1);
        self.own[on(v, self.down) * self.across + on(u, self.across)]
    }
}

type Block = [[u8; 4]; SIDE * SIDE];

fn unpack(
    blocks: &[u8],
    across: usize,
    down: usize,
    size: usize,
    one: impl Fn(&[u8]) -> Block,
) -> Option<Vec<[u8; 4]>> {
    let mut found = vec![[0; 4]; across * down];
    let wide = across.div_ceil(SIDE);
    for number in 0..wide * down.div_ceil(SIDE) {
        let block = one(blocks.get(number * size..(number + 1) * size)?);
        let (left, top) = (number % wide * SIDE, number / wide * SIDE);
        for (at, pixel) in block.into_iter().enumerate() {
            let (x, y) = (left + at % SIDE, top + at / SIDE);
            if x < across && y < down {
                found[y * across + x] = pixel;
            }
        }
    }
    Some(found)
}

/// The colours of a block: two are given, two lie between them. *holes*: in BC1 the last of them
/// is a hole when the first is not the greater one.
fn colors(own: &[u8], holes: bool) -> Block {
    let [first, second] = [0, 2].map(|at| u16::from_le_bytes([own[at], own[at + 1]]));
    let whole = |own: u16| {
        let [red, green, blue] = [own >> 11, own >> 5 & 63, own & 31].map(|own| own as u8);
        [red << 3 | red >> 2, green << 2 | green >> 4, blue << 3 | blue >> 2]
    };
    let (one, other) = (whole(first), whole(second));
    let mix = |a: u16, b: u16| {
        std::array::from_fn::<u8, 3, _>(|at| {
            ((a * u16::from(one[at]) + b * u16::from(other[at])) / (a + b)) as u8
        })
    };
    let full = |[red, green, blue]: [u8; 3]| [red, green, blue, 255];
    let four = if first > second || !holes {
        [full(one), full(other), full(mix(2, 1)), full(mix(1, 2))]
    } else {
        [full(one), full(other), full(mix(1, 1)), [0; 4]]
    };
    let which = u32::from_le_bytes([own[4], own[5], own[6], own[7]]);
    std::array::from_fn(|at| four[(which >> (2 * at) & 3) as usize])
}

fn with(mut own: Block, alpha: impl Fn(usize) -> u8) -> Block {
    own.iter_mut().enumerate().for_each(|(at, pixel)| pixel[3] = alpha(at));
    own
}

/// The alpha of a pixel of BC3: two are given, the others lie between them.
pub fn blended(own: &[u8], at: usize) -> u8 {
    let (first, second) = (u16::from(own[0]), u16::from(own[1]));
    let bits = own[2..8].iter().rev().fold(0_u64, |sum, &byte| sum << 8 | u64::from(byte));
    let which = (bits >> (3 * at) & 7) as u16;
    let between = |steps: u16| ((first * (steps - which + 1) + second * (which - 1)) / steps) as u8;
    match which {
        0 => own[0],
        1 => own[1],
        _ if first > second => between(7),
        6 => 0,
        7 => 255,
        _ => between(5),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heights_are_pictures_of_one_number() {
        let mut file = vec![0; 128];
        file[..8].copy_from_slice(b"DDS \x7C\0\0\0");
        for (at, own) in
            [(12, 4_u32), (16, 4), (28, 1), (80, 4), (84, u32::from_le_bytes(*b"BC4U"))]
        {
            file[at..at + 4].copy_from_slice(&own.to_le_bytes());
        }
        // From 200 to 40: the first pixel has the first of them, the second one the other, all others the first.
        file.extend([200, 40, 0b1000, 0, 0, 0, 0, 0]);
        assert!(Pixels::read(&file, 4).is_none());
        let own = Pixels::read_all(&file, 4).unwrap();
        assert_eq!(own.own[..3], [[200, 0, 0, 255], [40, 0, 0, 255], [200, 0, 0, 255]]);
    }

    #[test]
    fn a_palette_is_plain_pixels_in_a_dds() {
        let mut file = vec![0; 128];
        file[..4].copy_from_slice(b"DDS ");
        for (at, own) in
            [(12, 1_u32), (16, 2), (80, 0x41), (88, 32), (92, 0xFF_0000), (96, 0xFF00), (100, 0xFF)]
        {
            file[at..at + 4].copy_from_slice(&own.to_le_bytes());
        }
        file.extend([1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(loose(&file), Some((2, 1, vec![3, 2, 1, 255, 7, 6, 5, 255])));
        assert_eq!(loose(&file[..130]), None);
    }

    #[test]
    fn a_block_of_two_colours() {
        // Red and blue; the pixels take the four in turn.
        let block = [0x00, 0xF8, 0x1F, 0x00, 0b11100100, 0b11100100, 0b11100100, 0b11100100];
        let [red, blue, more, less, ..] = colors(&block, true);
        assert_eq!((red, blue), ([255, 0, 0, 255], [0, 0, 255, 255]));
        assert_eq!((more, less), ([170, 0, 85, 255], [85, 0, 170, 255]));
        let holes = [0x1F, 0x00, 0x00, 0xF8, 0xFF, 0, 0, 0];
        assert_eq!(colors(&holes, true)[0], [0; 4]);
        assert_eq!(colors(&holes, false)[0][3], 255);
    }

    #[test]
    fn a_colour_between_pixels() {
        let own = Pixels { across: 2, down: 1, own: vec![[0; 4], [255; 4]] };
        assert_eq!([own.between(0.25, 0.5)[0], own.between(0.5, 0.5)[0]], [0.0, 0.5]);
        assert_eq!([own.between(1.75, 3.0)[0], own.between(0.0, 0.0)[0]], [1.0, 0.5]);
    }

    #[test]
    fn the_alphas_between() {
        let block = [255, 0, 0b10, 0, 0, 0, 0, 0]; // the first pixel takes the number 2
        assert_eq!((blended(&block, 0), blended(&block, 1)), (218, 255));
    }

    #[test]
    fn a_picture_of_half_floats_has_all_its_sizes() {
        let mut own = vec![0; 128 + (4 * 2 + 2 + 1) * 8];
        own[..4].copy_from_slice(b"DDS ");
        for (at, value) in [(12, 2_u32), (16, 4), (28, 9), (80, 4), (84, 113)] {
            own[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        let sizes = |file: &[u8]| {
            halves(file).map(|own| own.iter().map(|own| (own.0, own.1, own.2.len())).collect())
        };
        assert_eq!(sizes(&own), Some(vec![(4, 2, 64), (2, 1, 16), (1, 1, 8)]));
        assert_eq!(sizes(&own[..own.len() - 1]), None::<Vec<_>>);
        own[84] = 116;
        assert_eq!(sizes(&own), None);
    }
}
