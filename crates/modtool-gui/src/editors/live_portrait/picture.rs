//! How a portrait is shown: what it is laid on, what is laid on it, and how
//! the camera frames it. And the pixels of a frame on their way from the
//! graphics card to the control.

use std::ops::Range;

use image::RgbaImage;

/// The framing of the still pictures of 2022: 1.3 times nearer than the
/// game's usual camera shows a portrait.
const NEARER: f64 = 1.3;

/// How much of a still picture is left 0, 1, 2 ... pixels from an edge at
/// which it fades into the window, of 255. Measured on the pictures of the
/// captain and of the researcher, which fade alike at their sides and at
/// their lower edge.
const FADE: [u32; 10] = [26, 51, 92, 143, 181, 209, 227, 237, 245, 250];

/// Over how many columns to each side the colour of a wall is averaged. The
/// few rows of a still picture that show nothing but wall have the grain of
/// its paper; continued downwards column by column, that would be stripes.
const SMOOTH: usize = 6;

/// How a portrait is shown.
pub(crate) struct Look {
    /// What is behind the portrait: red, green, blue, alpha of every pixel.
    pub backdrop: Vec<u8>,
    /// What lies on it, the same way; empty: nothing does.
    pub veil: Vec<u8>,
    /// How much nearer than the game's camera it is shown, the top edge kept.
    pub zoom: f64,
    /// How far down it is moved after that, in heights of the picture.
    pub lower: f64,
}

impl Look {
    /// A portrait before a picture, framed like the still pictures of the
    /// residents.
    pub(crate) fn before(backdrop: RgbaImage) -> Self {
        Self {
            backdrop: backdrop.into_raw(),
            veil: Vec::new(),
            zoom: NEARER,
            lower: 0.0,
        }
    }

    /// A portrait in the place of a still picture that shows somebody before
    /// a wall and fades into the window at its edges: before the same wall,
    /// and fading in the same way. `wall` are the rows of the still picture
    /// in which nothing stands before the wall. The wall of these pictures
    /// changes from left to right only, so each column of it is continued
    /// downwards behind the portrait, without its grain.
    pub(crate) fn of_still(still: &RgbaImage, wall: Range<u32>, zoom: f64, lower: f64) -> Self {
        let (width, height) = still.dimensions();
        let fade = FADE.len() as u32;
        // The colour of the window, into which the picture fades.
        let window = still.pixels().next().map_or([0; 4], |pixel| pixel.0);
        let rows = wall.start.min(height)..wall.end.min(height);
        let wall_of = |x: u32| {
            // At its sides the still picture has faded already: there the
            // wall goes on as it is where the fading ends.
            let x = if width > 2 * fade {
                x.clamp(fade, width - 1 - fade)
            } else {
                x
            };
            let mut sums = [0_u32; 3];
            for y in rows.clone() {
                let pixel = still.get_pixel(x, y).0;
                (0..3).for_each(|channel| sums[channel] += u32::from(pixel[channel]));
            }
            let count = rows.len().max(1) as u32;
            sums.map(|sum| ((sum + count / 2) / count) as u8)
        };
        let grainy: Vec<[u8; 3]> = (0..width).map(wall_of).collect();
        let last = grainy.len().saturating_sub(1);
        let smooth = |x: usize| {
            let mut sums = [0_u32; 3];
            // Beyond the sides the wall goes on as it is at them.
            for near in x..=x + 2 * SMOOTH {
                let wall = grainy[near.saturating_sub(SMOOTH).min(last)];
                (0..3).for_each(|channel| sums[channel] += u32::from(wall[channel]));
            }
            let count = 2 * SMOOTH as u32 + 1;
            sums.map(|sum| ((sum + count / 2) / count) as u8)
        };
        let walls: Vec<[u8; 3]> = (0..grainy.len()).map(smooth).collect();
        let kept = |from_edge: u32| FADE.get(from_edge as usize).copied().unwrap_or(255);
        let (mut backdrop, mut veil) = (Vec::new(), Vec::new());
        for y in 0..height {
            for x in 0..width {
                let [red, green, blue] = walls[x as usize];
                backdrop.extend([red, green, blue, 255]);
                let edges = [x, width - 1 - x, y, height - 1 - y];
                let left = edges
                    .iter()
                    .fold(255, |left, &edge| (left * kept(edge) + 127) / 255);
                veil.extend([window[0], window[1], window[2], (255 - left) as u8]);
            }
        }
        Self {
            backdrop,
            veil,
            zoom,
            lower,
        }
    }
}

/// Put a picture without background on its backdrop: both red, green, blue,
/// alpha for every pixel, the picture's colours not multiplied by its alpha.
/// The result is opaque.
pub(super) fn over(picture: &mut [u8], backdrop: &[u8]) {
    let fronts = picture.as_chunks_mut::<4>().0.iter_mut();
    for (front, back) in fronts.zip(backdrop.as_chunks::<4>().0) {
        let alpha = u32::from(front[3]);
        for channel in 0..3 {
            let mixed =
                u32::from(front[channel]) * alpha + u32::from(back[channel]) * (255 - alpha);
            front[channel] = ((mixed + 127) / 255) as u8;
        }
        front[3] = 255;
    }
}

/// Lay a veil on an opaque picture, which stays opaque: the same pixels, the
/// veil's colours not multiplied by its alpha.
pub(super) fn veiled(picture: &mut [u8], veil: &[u8]) {
    let backs = picture.as_chunks_mut::<4>().0.iter_mut();
    for (back, front) in backs.zip(veil.as_chunks::<4>().0) {
        let alpha = u32::from(front[3]);
        // Most of a veil is clear.
        if alpha == 0 {
            continue;
        }
        for channel in 0..3 {
            let mixed =
                u32::from(front[channel]) * alpha + u32::from(back[channel]) * (255 - alpha);
            back[channel] = ((mixed + 127) / 255) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_lies_on_its_backdrop() {
        // Clear, opaque, and half of a white pixel over black.
        let mut picture = vec![9, 9, 9, 0, 200, 100, 50, 255, 255, 255, 255, 128];
        let backdrop = [10, 20, 30, 255, 1, 2, 3, 255, 0, 0, 0, 255];
        over(&mut picture, &backdrop);
        assert_eq!(
            picture,
            [10, 20, 30, 255, 200, 100, 50, 255, 128, 128, 128, 255]
        );
    }

    #[test]
    fn a_veil_lies_on_a_picture() {
        // Clear, opaque, and half of a white veil over black.
        let mut picture = vec![10, 20, 30, 255, 200, 100, 50, 255, 0, 0, 0, 255];
        let veil = [9, 9, 9, 0, 1, 2, 3, 255, 255, 255, 255, 128];
        veiled(&mut picture, &veil);
        assert_eq!(picture, [10, 20, 30, 255, 1, 2, 3, 255, 128, 128, 128, 255]);
    }

    /// A still picture of 60 by 30: the window's colour in its first pixel,
    /// a wall that gets lighter from left to right and has a grain, and
    /// somebody dark before it from row 12 on.
    fn still() -> RgbaImage {
        RgbaImage::from_fn(60, 30, |x, y| {
            // Every other column and every other row is lighter by 6.
            let wall = 100 + x as u8 * 2 + (x as u8 % 2) * 6 + (y as u8 % 2) * 6 - 6;
            match (x, y) {
                (0, 0) => image::Rgba([218, 207, 167, 255]),
                (10..50, 12..) => image::Rgba([20, 10, 5, 255]),
                _ => image::Rgba([wall, wall, wall - 50, 255]),
            }
        })
    }

    #[test]
    fn the_wall_of_a_still_picture_goes_on_behind_the_portrait() {
        let look = Look::of_still(&still(), 6..12, 1.1, 0.05);
        assert_eq!((look.zoom, look.lower), (1.1, 0.05));
        let backdrop = RgbaImage::from_raw(60, 30, look.backdrop).expect("60 by 30");
        let wall = |x: u32, y: u32| backdrop.get_pixel(x, y).0;
        for (x, y, pixel) in backdrop.enumerate_pixels() {
            assert_eq!(pixel.0[3], 255);
            // Every column is the same from top to bottom.
            assert_eq!(pixel.0, wall(x, 0), "at {x}, {y}");
            // No pixel of whoever stands before the wall, and none of its grain.
            assert_eq!(pixel.0[2] + 50, pixel.0[0]);
            if (1..60).contains(&x) {
                let step = pixel.0[0] - wall(x - 1, y)[0];
                assert!(step <= 3, "{step} from {} to {x}", x - 1);
            }
        }
        // In the middle the wall is the still picture's, without the grain:
        // 100 + 2 * 30 - 6, half of the 6 of the rows, and that of the
        // columns for 6 of 13 columns.
        assert_eq!(wall(30, 20), [160, 160, 110, 255]);
        // At the sides it goes on as it is where the fading ends.
        assert_eq!(wall(0, 5), wall(3, 25));
        assert_eq!(wall(59, 5), wall(56, 25));
        assert!(wall(0, 5)[0] < wall(20, 5)[0] && wall(20, 5)[0] < wall(59, 5)[0]);
    }

    #[test]
    fn a_portrait_fades_into_the_window_where_its_still_picture_does() {
        let look = Look::of_still(&still(), 6..12, 1.0, 0.0);
        let veil = RgbaImage::from_raw(60, 30, look.veil).expect("60 by 30");
        let alpha = |x, y| veil.get_pixel(x, y).0[3];
        assert!(veil.pixels().all(|pixel| pixel.0[..3] == [218, 207, 167]));
        // Nothing of it in the middle, most of it at the edges.
        assert_eq!((alpha(30, 15), alpha(10, 10), alpha(49, 19)), (0, 0, 0));
        assert_eq!(alpha(0, 15), 255 - 26);
        assert_eq!(
            (alpha(59, 15), alpha(30, 0), alpha(30, 29)),
            (229, 229, 229)
        );
        assert_eq!(alpha(3, 15), 255 - 143);
        assert!(alpha(9, 15) > 0 && alpha(9, 15) < alpha(8, 15));
        // Two edges fade a corner more than one.
        assert!(alpha(0, 0) > alpha(0, 15) && alpha(2, 2) > alpha(2, 15));

        // A picture before a picture has no veil.
        let plain = Look::before(still());
        assert!(plain.veil.is_empty() && plain.backdrop.len() == 60 * 30 * 4);
        assert_eq!((plain.zoom, plain.lower), (NEARER, 0.0));
    }
}
