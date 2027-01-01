//! Reads PNG files as the games and this program ship them: eight bits a colour, with or without alpha.
use crate::inflate::inflate;

pub struct Picture {
    pub size: [usize; 2],
    /// 3: red, green, blue; 4: and alpha.
    pub channels: usize,
    pub pixels: Vec<u8>,
}

/// None: damaged, or another sort of PNG.
pub fn read(file: &[u8]) -> Option<Picture> {
    let mut rest = file.strip_prefix(b"\x89PNG\r\n\x1a\n")?;
    let (mut size, mut channels, mut packed) = ([0_u32; 2], 0, Vec::new());
    while let Some((length, after)) = rest.split_first_chunk::<4>() {
        let length = u32::from_be_bytes(*length) as usize;
        let (kind, after) = after.split_first_chunk::<4>()?;
        let own = after.get(..length)?;
        match kind {
            b"IHDR" => {
                let (sizes, sort) = own.split_at_checked(8)?;
                channels = match sort {
                    [8, 2, 0, 0, 0] => 3,
                    [8, 6, 0, 0, 0] => 4,
                    _ => return None,
                };
                let side = |own: &[u8]| own.try_into().map_or(0, u32::from_be_bytes);
                size = [side(&sizes[..4]), side(&sizes[4..])];
            }
            b"IDAT" => packed.extend_from_slice(own),
            _ => {}
        }
        rest = after.get(length + 4..)?; // behind its checksum
    }
    let size = size.map(|own| own as usize);
    let row = size[0].checked_mul(channels).filter(|&row| row > 0)?;
    let lines = inflate(&packed, (row + 1).checked_mul(size[1])?)?;
    let mut pixels = vec![0; row * size[1]];
    for (at, line) in lines.chunks_exact(row + 1).enumerate() {
        let (done, own) = pixels.split_at_mut(at * row);
        let above = if at == 0 { &[][..] } else { &done[(at - 1) * row..] };
        restore(line[0], &line[1..], above, &mut own[..row], channels)?;
    }
    Some(Picture { size, channels, pixels })
}

/// A line says how each byte differs from what its neighbours let expect (PNG specification, 9.2).
fn restore(filter: u8, line: &[u8], above: &[u8], own: &mut [u8], channels: usize) -> Option<()> {
    for at in 0..own.len() {
        let left = if at < channels { 0 } else { own[at - channels] };
        let up = above.get(at).copied().unwrap_or(0);
        let corner = if at < channels { 0 } else { above.get(at - channels).copied().unwrap_or(0) };
        let expected = match filter {
            0 => 0,
            1 => left,
            2 => up,
            3 => left.midpoint(up),
            4 => {
                let [a, b, c] = [left, up, corner].map(i16::from);
                let far = |own: i16| (a + b - c - own).abs();
                if far(a) <= far(b) && far(a) <= far(c) {
                    left
                } else if far(b) <= far(c) {
                    up
                } else {
                    corner
                }
            }
            _ => return None,
        };
        own[at] = line[at].wrapping_add(expected);
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::png::packed;

    #[test]
    fn what_was_written_is_read_again() {
        for channels in [3, 4] {
            let pixels: Vec<u8> = (0..7 * 5 * channels).map(|at| (at * at % 251) as u8).collect();
            let own = read(&packed(&pixels, 7, channels).unwrap()).unwrap();
            assert_eq!((own.size, own.channels, own.pixels), ([7, 5], channels, pixels));
        }
    }

    #[test]
    fn every_way_to_expect_a_byte() {
        let above = [10, 20, 30, 40, 50, 60];
        let up = [11, 21, 31, 41, 51, 61];
        let wanted = [[1; 6], [1, 1, 1, 2, 2, 2], up, [6, 11, 16, 24, 31, 39], up];
        for (filter, wanted) in wanted.iter().enumerate() {
            let mut own = [0; 6];
            restore(filter as u8, &[1; 6], &above, &mut own, 3).unwrap();
            assert_eq!(own, *wanted, "{filter}");
        }
        assert!(restore(5, &[1], &[], &mut [0], 3).is_none());
    }

    #[test]
    fn a_damaged_file_is_none() {
        let file = packed(&[7; 300], 10, 3).unwrap();
        assert!(read(&file[..file.len() / 2]).is_none() && read(b"text").is_none());
    }
}
