//! The pixels of a frame on their way from the graphics card to the control.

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
}
