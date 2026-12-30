//! Tests for the pure-Rust GIF87a/GIF89a decoder (`src/gif.rs`) and the
//! shipped F05 `res/wheel.gif`.
//!
//! The [`GifBuilder`] / [`lzw_compress`] helpers generate valid GIF fixtures
//! without touching the network or temporary system directories; file I/O
//! tests write only under `target/tmp/gif/`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use modtool_gui::gif::{
    GifError, GifImage, GifLimits, MAX_GIF_DECODED_BYTES, MAX_GIF_DIMENSION, MAX_GIF_FRAMES,
    decode_gif, decode_gif_file, decode_gif_with_limits,
};

const RED: [u8; 3] = [255, 0, 0];
const GREEN: [u8; 3] = [0, 255, 0];
const BLUE: [u8; 3] = [0, 0, 255];
const YELLOW: [u8; 3] = [255, 255, 0];
const MAGENTA: [u8; 3] = [255, 0, 255];

fn rgba(rgb: [u8; 3]) -> [u8; 4] {
    [rgb[0], rgb[1], rgb[2], 255]
}

fn pixel(image: &GifImage, frame: usize, x: u32, y: u32) -> [u8; 4] {
    assert!(x < image.width && y < image.height);
    let stride = (image.width * 4) as usize;
    let offset = y as usize * stride + x as usize * 4;
    let rgba = &image.frames[frame].rgba;
    [
        rgba[offset],
        rgba[offset + 1],
        rgba[offset + 2],
        rgba[offset + 3],
    ]
}

// ---------------------------------------------------------------------------
// Generated GIF fixture builder (reusable by other decoder/splash tests)
// ---------------------------------------------------------------------------

/// LSB-first variable-width bit writer for LZW code streams.
struct BitWriter {
    bytes: Vec<u8>,
    accumulator: u32,
    bits: u32,
}

impl BitWriter {
    fn new() -> Self {
        Self {
            bytes: Vec::new(),
            accumulator: 0,
            bits: 0,
        }
    }

    fn write(&mut self, code: u16, width: u8) {
        self.accumulator |= u32::from(code) << self.bits;
        self.bits += u32::from(width);
        while self.bits >= 8 {
            self.bytes.push((self.accumulator & 0xFF) as u8);
            self.accumulator >>= 8;
            self.bits -= 8;
        }
    }

    fn finish(mut self) -> Vec<u8> {
        if self.bits > 0 {
            self.bytes.push((self.accumulator & 0xFF) as u8);
        }
        self.bytes
    }
}

/// Minimal GIF LZW compressor (dictionary coding, clear/end codes, code width
/// growth, table-full clear). `pixels` are palette indices.
pub fn lzw_compress(min_code_size: u8, pixels: &[u8]) -> Vec<u8> {
    let clear = 1u16 << min_code_size;
    let end = clear + 1;
    let mut next_code = end + 1;
    let mut code_size = min_code_size + 1;
    let mut writer = BitWriter::new();
    writer.write(clear, code_size);
    if pixels.is_empty() {
        writer.write(end, code_size);
        return writer.finish();
    }
    let mut dictionary: HashMap<(u16, u8), u16> = HashMap::new();
    let mut current = u16::from(pixels[0]);
    for &byte in &pixels[1..] {
        if let Some(&code) = dictionary.get(&(current, byte)) {
            current = code;
            continue;
        }
        // The encoder is one dictionary entry ahead of the decoder, so the
        // data-code width grows when `next_code` passes `1 << code_size`.
        while next_code > (1u16 << code_size) && code_size < 12 {
            code_size += 1;
        }
        writer.write(current, code_size);
        if next_code < 4096 {
            dictionary.insert((current, byte), next_code);
            next_code += 1;
        } else {
            writer.write(clear, code_size);
            dictionary.clear();
            next_code = end + 1;
            code_size = min_code_size + 1;
        }
        current = u16::from(byte);
    }
    while next_code > (1u16 << code_size) && code_size < 12 {
        code_size += 1;
    }
    writer.write(current, code_size);
    // After the decoder reads the final data code it adds one last entry if
    // the table is not full, which can bump the width before the end code.
    while next_code >= (1u16 << code_size) && code_size < 12 {
        code_size += 1;
    }
    writer.write(end, code_size);
    writer.finish()
}

fn write_sub_blocks(data: &mut Vec<u8>, payload: &[u8]) {
    for chunk in payload.chunks(255) {
        data.push(chunk.len() as u8);
        data.extend_from_slice(chunk);
    }
    data.push(0);
}

/// Builder for small valid (or intentionally malformed) GIF89a fixtures.
pub struct GifBuilder {
    data: Vec<u8>,
    /// Minimum LZW code size matching the global colour table.
    gct_min_code_size: u8,
}

impl GifBuilder {
    /// Start a GIF89a with a global colour table padded to a power of two
    /// (at least 2 entries).
    pub fn new(width: u16, height: u16, palette: &[[u8; 3]], background: u8) -> Self {
        let entries = palette.len().next_power_of_two().max(2);
        assert!(entries <= 256, "palette too large");
        let size_code = (entries.trailing_zeros() - 1) as u8;
        let mut data = Vec::new();
        data.extend_from_slice(b"GIF89a");
        data.extend_from_slice(&width.to_le_bytes());
        data.extend_from_slice(&height.to_le_bytes());
        // Global colour table flag | 8-bit colour resolution | size code.
        data.push(0x80 | 0x70 | size_code);
        data.push(background);
        data.push(0); // pixel aspect ratio
        for index in 0..entries {
            let rgb = palette.get(index).copied().unwrap_or([0, 0, 0]);
            data.extend_from_slice(&rgb);
        }
        Self {
            data,
            gct_min_code_size: entries.trailing_zeros().max(2) as u8,
        }
    }

    pub fn add_gce(&mut self, delay_cs: u16, disposal: u8, transparent: Option<u8>) {
        let packed = ((disposal & 0x07) << 2) | u8::from(transparent.is_some());
        self.data.extend_from_slice(&[0x21, 0xF9, 0x04, packed]);
        self.data.extend_from_slice(&delay_cs.to_le_bytes());
        self.data.push(transparent.unwrap_or(0));
        self.data.push(0);
    }

    pub fn add_loop_extension(&mut self, count: u16) {
        self.data.extend_from_slice(&[0x21, 0xFF, 0x0B]);
        self.data.extend_from_slice(b"NETSCAPE2.0");
        self.data.extend_from_slice(&[0x03, 0x01]);
        self.data.extend_from_slice(&count.to_le_bytes());
        self.data.push(0);
    }

    pub fn add_comment(&mut self, text: &[u8]) {
        self.data.extend_from_slice(&[0x21, 0xFE]);
        write_sub_blocks(&mut self.data, text);
    }

    pub fn add_plain_text(&mut self, text: &[u8]) {
        self.data.extend_from_slice(&[0x21, 0x01, 0x0C]);
        self.data.extend_from_slice(&[0u8; 12]);
        write_sub_blocks(&mut self.data, text);
    }

    pub fn add_app_extension(&mut self, identifier: &[u8], payload: &[u8]) {
        assert!(!identifier.is_empty() && identifier.len() <= 255);
        self.data
            .extend_from_slice(&[0x21, 0xFF, identifier.len() as u8]);
        self.data.extend_from_slice(identifier);
        write_sub_blocks(&mut self.data, payload);
    }

    /// Add an image descriptor + LZW sub-blocks. `pixels` are palette indices
    /// in encoded row order (row-major, or GIF interlace pass order when
    /// `interlaced` is true).
    #[allow(clippy::too_many_arguments)]
    pub fn add_image(
        &mut self,
        left: u16,
        top: u16,
        width: u16,
        height: u16,
        pixels: &[u8],
        interlaced: bool,
        local_palette: Option<&[[u8; 3]]>,
    ) {
        let min_code_size = match local_palette {
            Some(palette) => {
                let entries = palette.len().next_power_of_two().max(2);
                entries.trailing_zeros().max(2) as u8
            }
            None => self.gct_min_code_size,
        };
        self.add_image_with_min_code(
            left,
            top,
            width,
            height,
            pixels,
            interlaced,
            local_palette,
            min_code_size,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn add_image_with_min_code(
        &mut self,
        left: u16,
        top: u16,
        width: u16,
        height: u16,
        pixels: &[u8],
        interlaced: bool,
        local_palette: Option<&[[u8; 3]]>,
        min_code_size: u8,
    ) {
        assert_eq!(pixels.len(), usize::from(width) * usize::from(height));
        self.data.push(0x2C);
        self.data.extend_from_slice(&left.to_le_bytes());
        self.data.extend_from_slice(&top.to_le_bytes());
        self.data.extend_from_slice(&width.to_le_bytes());
        self.data.extend_from_slice(&height.to_le_bytes());
        let mut flags = 0u8;
        if interlaced {
            flags |= 0x40;
        }
        if let Some(palette) = local_palette {
            let entries = palette.len().next_power_of_two().max(2);
            flags |= 0x80 | ((entries.trailing_zeros() - 1) as u8);
        }
        self.data.push(flags);
        if let Some(palette) = local_palette {
            let entries = palette.len().next_power_of_two().max(2);
            for index in 0..entries {
                let rgb = palette.get(index).copied().unwrap_or([0, 0, 0]);
                self.data.extend_from_slice(&rgb);
            }
        }
        self.data.push(min_code_size);
        let encoded = lzw_compress(min_code_size, pixels);
        write_sub_blocks(&mut self.data, &encoded);
    }

    pub fn finish(mut self) -> Vec<u8> {
        self.data.push(0x3B);
        self.data
    }
}

/// Row order of GIF interlaced image data for a given height.
fn interlace_pass_rows(height: usize) -> Vec<usize> {
    let mut rows = Vec::with_capacity(height);
    for (start, step) in [(0usize, 8usize), (4, 8), (2, 4), (1, 2)] {
        let mut row = start;
        while row < height {
            rows.push(row);
            row += step;
        }
    }
    rows
}

fn two_frame_gif() -> Vec<u8> {
    let mut builder = GifBuilder::new(2, 2, &[RED, BLUE], 0);
    builder.add_gce(10, 1, None);
    builder.add_image(0, 0, 2, 2, &[0, 1, 1, 0], false, None);
    builder.add_gce(25, 0, Some(0));
    builder.add_image(0, 1, 2, 1, &[0, 1], false, None);
    builder.finish()
}

fn scratch_dir() -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp/gif");
    std::fs::create_dir_all(&dir).expect("create target/tmp/gif");
    dir
}

fn wheel_gif_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ModTool_5.5/ModTool/res/wheel.gif")
}

// ---------------------------------------------------------------------------
// Hand-built fixtures
// ---------------------------------------------------------------------------

#[test]
fn minimal_two_frame_gif_decodes_delay_transparency_and_deltas() {
    let gif = decode_gif(&two_frame_gif()).expect("valid 2x2 two-frame GIF");
    assert_eq!((gif.width, gif.height), (2, 2));
    assert_eq!(gif.loop_count, None, "no NETSCAPE loop extension");
    assert_eq!(gif.frames.len(), 2);

    let first = &gif.frames[0];
    assert_eq!(first.delay_ms, 100, "10 centiseconds = 100 ms");
    assert_eq!(first.disposal, 1);
    assert_eq!((first.left, first.top, first.w, first.h), (0, 0, 2, 2));
    assert_eq!(first.transparent_index, None);
    assert!(!first.interlaced);
    assert_eq!(first.rgba.len(), 2 * 2 * 4);
    assert_eq!(pixel(&gif, 0, 0, 0), rgba(RED));
    assert_eq!(pixel(&gif, 0, 1, 0), rgba(BLUE));
    assert_eq!(pixel(&gif, 0, 0, 1), rgba(BLUE));
    assert_eq!(pixel(&gif, 0, 1, 1), rgba(RED));

    let second = &gif.frames[1];
    assert_eq!(second.delay_ms, 250, "25 centiseconds = 250 ms");
    assert_eq!(second.disposal, 0);
    assert_eq!((second.left, second.top, second.w, second.h), (0, 1, 2, 1));
    assert_eq!(second.transparent_index, Some(0));
    // Bottom-left pixel index 0 is transparent (leaves the blue underneath);
    // bottom-right index 1 is opaque blue; the top row is untouched.
    assert_eq!(pixel(&gif, 1, 0, 0), rgba(RED));
    assert_eq!(pixel(&gif, 1, 1, 0), rgba(BLUE));
    assert_eq!(pixel(&gif, 1, 0, 1), rgba(BLUE));
    assert_eq!(pixel(&gif, 1, 1, 1), rgba(BLUE));

    let image = gif.frame_image(1).expect("frame image");
    assert_eq!(image.dimensions(), (2, 2));
    assert_eq!(image.get_pixel(1, 0).0, rgba(BLUE));
    assert!(gif.frame_image(2).is_none());
}

#[test]
fn interlaced_gif_reorders_rows_into_logical_order() {
    // 4x8, each logical row y has palette index y % 4.
    let logical: Vec<u8> = (0..8)
        .flat_map(|y| std::iter::repeat_n((y % 4) as u8, 4))
        .collect();
    let rows = interlace_pass_rows(8);
    assert_eq!(rows, vec![0, 4, 2, 6, 1, 3, 5, 7]);
    let mut encoded = Vec::with_capacity(32);
    for &row in &rows {
        encoded.extend_from_slice(&logical[row * 4..row * 4 + 4]);
    }
    let mut builder = GifBuilder::new(4, 8, &[RED, GREEN, BLUE, YELLOW], 0);
    builder.add_image(0, 0, 4, 8, &encoded, true, None);
    let gif = decode_gif(&builder.finish()).expect("interlaced GIF");
    assert!(gif.frames[0].interlaced);
    let palette = [RED, GREEN, BLUE, YELLOW];
    for y in 0..8u32 {
        for x in 0..4u32 {
            assert_eq!(
                pixel(&gif, 0, x, y),
                rgba(palette[(y % 4) as usize]),
                "pixel ({x},{y})"
            );
        }
    }
}

#[test]
fn disposal_restore_background_and_previous_are_applied() {
    let mut builder = GifBuilder::new(3, 1, &[RED, GREEN, BLUE, [0, 0, 0]], 1);
    // Frame 0: full red row, keep (disposal 1).
    builder.add_gce(0, 1, None);
    builder.add_image(0, 0, 3, 1, &[0, 0, 0], false, None);
    // Frame 1: green pixel at x=1, restore to background (disposal 2).
    builder.add_gce(3, 2, None);
    builder.add_image(1, 0, 1, 1, &[1], false, None);
    // Frame 2: blue pixel at x=1, restore to previous (disposal 3).
    builder.add_gce(4, 3, None);
    builder.add_image(1, 0, 1, 1, &[2], false, None);
    // Frame 3: transparent index 1 at x=1 leaves the disposed canvas.
    builder.add_gce(5, 0, Some(1));
    builder.add_image(1, 0, 1, 1, &[1], false, None);
    let gif = decode_gif(&builder.finish()).expect("disposal GIF");
    assert_eq!(gif.frames.len(), 4);

    assert_eq!(gif.frames[0].delay_ms, 0);
    assert_eq!(gif.frames[0].disposal, 1);
    for x in 0..3 {
        assert_eq!(pixel(&gif, 0, x, 0), rgba(RED));
    }

    assert_eq!(gif.frames[1].delay_ms, 30);
    assert_eq!(gif.frames[1].disposal, 2);
    assert_eq!(pixel(&gif, 1, 0, 0), rgba(RED));
    assert_eq!(pixel(&gif, 1, 1, 0), rgba(GREEN));
    assert_eq!(pixel(&gif, 1, 2, 0), rgba(RED));

    assert_eq!(gif.frames[2].delay_ms, 40);
    assert_eq!(gif.frames[2].disposal, 3);
    assert_eq!(pixel(&gif, 2, 0, 0), rgba(RED));
    assert_eq!(pixel(&gif, 2, 1, 0), rgba(BLUE));
    assert_eq!(pixel(&gif, 2, 2, 0), rgba(RED));

    assert_eq!(gif.frames[3].delay_ms, 50);
    assert_eq!(gif.frames[3].disposal, 0);
    assert_eq!(gif.frames[3].transparent_index, Some(1));
    assert_eq!(pixel(&gif, 3, 0, 0), rgba(RED));
    assert_eq!(pixel(&gif, 3, 1, 0), [0, 0, 0, 0]);
    assert_eq!(pixel(&gif, 3, 2, 0), rgba(RED));
}

#[test]
fn local_color_table_overrides_global_palette() {
    let mut builder = GifBuilder::new(2, 1, &[RED, GREEN], 0);
    builder.add_image(0, 0, 2, 1, &[0, 1], false, Some(&[YELLOW, MAGENTA]));
    let gif = decode_gif(&builder.finish()).expect("LCT GIF");
    assert_eq!(pixel(&gif, 0, 0, 0), rgba(YELLOW));
    assert_eq!(pixel(&gif, 0, 1, 0), rgba(MAGENTA));
}

#[test]
fn loop_extensions_and_metadata_extensions_are_parsed_or_skipped() {
    let mut builder = GifBuilder::new(1, 1, &[RED, BLUE], 0);
    builder.add_loop_extension(3);
    builder.add_comment(b"a comment that is skipped");
    builder.add_app_extension(b"XMP DataXMP", b"unknown application payload");
    // A GCE consumed by a plain-text rendering block must not leak to the
    // following image.
    builder.add_gce(99, 2, Some(1));
    builder.add_plain_text(b"plain text is skipped");
    builder.add_image(0, 0, 1, 1, &[0], false, None);
    builder.add_gce(7, 1, None);
    builder.add_image(0, 0, 1, 1, &[1], false, None);
    let gif = decode_gif(&builder.finish()).expect("extensions GIF");
    assert_eq!(gif.loop_count, Some(3));
    assert_eq!(gif.frames.len(), 2);
    assert_eq!(gif.frames[0].delay_ms, 0);
    assert_eq!(gif.frames[0].disposal, 0);
    assert_eq!(gif.frames[0].transparent_index, None);
    assert_eq!(pixel(&gif, 0, 0, 0), rgba(RED));
    assert_eq!(gif.frames[1].delay_ms, 70);
    assert_eq!(gif.frames[1].disposal, 1);
    assert_eq!(pixel(&gif, 1, 0, 0), rgba(BLUE));

    let mut infinite = GifBuilder::new(1, 1, &[RED, BLUE], 0);
    infinite.add_loop_extension(0);
    infinite.add_image(0, 0, 1, 1, &[0], false, None);
    assert_eq!(decode_gif(&infinite.finish()).unwrap().loop_count, Some(0));
}

#[test]
fn lzw_dictionary_growth_kwkwk_and_multi_sub_block_streams() {
    // "00000" compresses to clear, 0, 6 (KwKwK special code), 6, end and
    // forces the code width to grow before the end code; literal-with-clear
    // encoding would need at least 5 bytes.
    let compressed = lzw_compress(2, &[0, 0, 0, 0, 0]);
    assert!(
        compressed.len() <= 3,
        "expected dictionary compression, got {} bytes",
        compressed.len()
    );
    let mut builder = GifBuilder::new(5, 1, &[RED, BLUE], 0);
    builder.add_image(0, 0, 5, 1, &[0, 0, 0, 0, 0], false, None);
    let gif = decode_gif(&builder.finish()).expect("KwKwK GIF");
    for x in 0..5 {
        assert_eq!(pixel(&gif, 0, x, 0), rgba(RED));
    }

    // 40 pixels cycling over 4 colours exercises dictionary codes, code width
    // growth and end-code width.
    let cycle: Vec<u8> = (0..40).map(|i| (i % 4) as u8).collect();
    let mut builder = GifBuilder::new(40, 1, &[RED, GREEN, BLUE, YELLOW], 0);
    builder.add_image(0, 0, 40, 1, &cycle, false, None);
    let gif = decode_gif(&builder.finish()).expect("dictionary GIF");
    let palette = [RED, GREEN, BLUE, YELLOW];
    for (x, &index) in cycle.iter().enumerate() {
        assert_eq!(pixel(&gif, 0, x as u32, 0), rgba(palette[index as usize]));
    }

    // 40x40 pseudo-random 256-colour frame: compressed data is split across
    // many 255-byte sub-blocks with LZW codes crossing sub-block boundaries.
    let palette: Vec<[u8; 3]> = (0..256)
        .map(|i| {
            [
                ((i * 7) & 0xFF) as u8,
                ((i * 13) & 0xFF) as u8,
                ((i * 29) & 0xFF) as u8,
            ]
        })
        .collect();
    let mut state = 0x1234_5678u32;
    let mut pixels = Vec::with_capacity(40 * 40);
    for _ in 0..40 * 40 {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        pixels.push((state >> 24) as u8);
    }
    let encoded = lzw_compress(8, &pixels);
    assert!(encoded.len() > 255, "fixture must span multiple sub-blocks");
    let mut builder = GifBuilder::new(40, 40, &palette, 0);
    builder.add_image(0, 0, 40, 40, &pixels, false, None);
    let gif = decode_gif(&builder.finish()).expect("multi-sub-block GIF");
    for y in 0..40u32 {
        for x in 0..40u32 {
            let index = pixels[(y * 40 + x) as usize];
            assert_eq!(
                pixel(&gif, 0, x, y),
                rgba(palette[index as usize]),
                "pixel ({x},{y})"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Shipped wheel.gif
// ---------------------------------------------------------------------------

#[test]
fn wheel_gif_decodes_expected_geometry_frames_delays_loops_and_pixels() {
    let path = wheel_gif_path();
    assert!(path.is_file(), "missing shipped asset {}", path.display());
    let bytes = std::fs::read(&path).expect("read wheel.gif");
    let gif = decode_gif(&bytes).expect("wheel.gif decodes");
    assert_eq!(decode_gif_file(&path).expect("decode_gif_file"), gif);
    assert_eq!((gif.width, gif.height), (151, 137));
    assert_eq!(gif.frames.len(), 9);
    assert_eq!(gif.loop_count, Some(0), "NETSCAPE2.0 endless loop");
    assert_eq!(gif.background, 166);
    assert_eq!(gif.background_rgba, Some([252, 252, 249]));

    // GCE delay 2 cs = 20 ms on all 9 frames, transparent index 255, disposal
    // 2 (restore background) except the last frame (disposal 1).
    for frame in &gif.frames {
        assert_eq!(frame.delay_ms, 20);
        assert_eq!(frame.transparent_index, Some(255));
        assert!(!frame.interlaced);
        assert_eq!(frame.rgba.len(), 151 * 137 * 4);
        assert!(matches!(frame.disposal, 1 | 2));
    }
    assert_eq!(gif.frames[0].disposal, 2);
    assert_eq!(gif.frames[7].disposal, 2);
    assert_eq!(gif.frames[8].disposal, 1);
    assert_eq!(
        (
            gif.frames[0].left,
            gif.frames[0].top,
            gif.frames[0].w,
            gif.frames[0].h
        ),
        (0, 0, 151, 137)
    );
    assert_eq!(
        (
            gif.frames[1].left,
            gif.frames[1].top,
            gif.frames[1].w,
            gif.frames[1].h
        ),
        (16, 9, 119, 119)
    );
    assert_eq!(
        (
            gif.frames[2].left,
            gif.frames[2].top,
            gif.frames[2].w,
            gif.frames[2].h
        ),
        (17, 10, 117, 117)
    );
    assert_eq!(
        (
            gif.frames[8].left,
            gif.frames[8].top,
            gif.frames[8].w,
            gif.frames[8].h
        ),
        (16, 9, 119, 119)
    );

    // Reference pixels sampled from GDI+ (System.Drawing) decoding of the
    // same shipped asset.
    assert_eq!(pixel(&gif, 0, 0, 0), [0, 0, 0, 0]);
    assert_eq!(pixel(&gif, 0, 72, 12), [24, 27, 28, 255]);
    assert_eq!(pixel(&gif, 0, 76, 12), [105, 64, 38, 255]);
    assert_eq!(pixel(&gif, 1, 5, 5), [0, 0, 0, 0]);
    assert_eq!(pixel(&gif, 1, 79, 9), [234, 234, 234, 255]);
    assert_eq!(pixel(&gif, 1, 76, 12), [201, 203, 201, 255]);
    assert_eq!(pixel(&gif, 1, 79, 12), [198, 131, 75, 255]);
    assert_eq!(pixel(&gif, 8, 5, 5), [0, 0, 0, 0]);
    assert_eq!(pixel(&gif, 8, 70, 9), [201, 203, 201, 255]);
    assert_eq!(pixel(&gif, 8, 67, 12), [61, 70, 73, 255]);
    assert_eq!(pixel(&gif, 8, 70, 12), [118, 61, 21, 255]);

    assert_ne!(gif.frames[0].rgba, gif.frames[1].rgba);
    assert_ne!(gif.frames[1].rgba, gif.frames[8].rgba);
    for frame in &gif.frames {
        let pixels = frame.rgba.as_chunks::<4>().0;
        assert!(pixels.iter().any(|p| p[3] == 255), "opaque wheel pixels");
        assert!(pixels.iter().any(|p| p[3] == 0), "transparent background");
    }
    let image = gif.frame_image(0).expect("wheel frame image");
    assert_eq!(image.dimensions(), (151, 137));
    assert_eq!(image.get_pixel(72, 12).0, [24, 27, 28, 255]);
}

// ---------------------------------------------------------------------------
// Malformed / truncated / oversized inputs
// ---------------------------------------------------------------------------

#[test]
fn malformed_and_truncated_inputs_error_cleanly() {
    assert!(matches!(
        decode_gif(&[]),
        Err(GifError::InvalidHeader | GifError::Truncated { .. })
    ));
    assert_eq!(decode_gif(b"GIF88a"), Err(GifError::InvalidHeader));
    assert!(matches!(
        decode_gif(b"GIF"),
        Err(GifError::InvalidHeader | GifError::Truncated { .. })
    ));
    assert!(matches!(
        decode_gif(b"GIF89a\x02\x00"),
        Err(GifError::Truncated { .. })
    ));

    // Every proper prefix of a valid two-frame GIF is rejected.
    let valid = two_frame_gif();
    for cut in 0..valid.len() {
        assert!(
            decode_gif(&valid[..cut]).is_err(),
            "prefix of {cut}/{} bytes must error",
            valid.len()
        );
    }
    // Bytes after the trailer are ignored.
    let mut with_trailer_junk = valid.clone();
    with_trailer_junk.extend_from_slice(b"trailing junk");
    assert_eq!(
        decode_gif(&with_trailer_junk).unwrap(),
        decode_gif(&valid).unwrap()
    );

    // Zero logical screen dimension.
    assert!(matches!(
        decode_gif(b"GIF89a\x00\x00\x02\x00\x80\x00\x00"),
        Err(GifError::InvalidImage(_))
    ));

    // Unknown block introducer.
    let mut builder = GifBuilder::new(2, 2, &[RED, BLUE], 0);
    let bad_offset = builder.data.len();
    builder.data.push(0x99);
    builder.data.push(0x3B);
    assert_eq!(
        decode_gif(&builder.data),
        Err(GifError::InvalidBlock {
            offset: bad_offset,
            byte: 0x99
        })
    );

    // GCE with wrong block size.
    let mut builder = GifBuilder::new(2, 2, &[RED, BLUE], 0);
    builder
        .data
        .extend_from_slice(&[0x21, 0xF9, 0x03, 0x00, 0x00, 0x00, 0x00, 0x3B]);
    assert!(matches!(
        decode_gif(&builder.data),
        Err(GifError::MalformedExtension(_))
    ));

    // Image rectangle outside the logical screen.
    let mut builder = GifBuilder::new(2, 2, &[RED, BLUE], 0);
    builder.add_image(1, 0, 2, 2, &[0, 0, 0, 0], false, None);
    assert!(matches!(
        decode_gif(&builder.finish()),
        Err(GifError::InvalidImage(_))
    ));

    // No image frames before the trailer.
    let builder = GifBuilder::new(2, 2, &[RED, BLUE], 0);
    assert_eq!(decode_gif(&builder.finish()), Err(GifError::NoFrames));

    // Invalid LZW minimum code sizes.
    for bad_min in [0u8, 1, 9, 12] {
        let mut builder = GifBuilder::new(1, 1, &[RED, BLUE], 0);
        builder.add_image_with_min_code(0, 0, 1, 1, &[0], false, None, bad_min);
        assert!(
            matches!(decode_gif(&builder.finish()), Err(GifError::InvalidLzw(_))),
            "min code size {bad_min}"
        );
    }

    // Truncated LZW sub-block chain (nonzero block length, missing bytes).
    let mut builder = GifBuilder::new(1, 1, &[RED, BLUE], 0);
    builder
        .data
        .extend_from_slice(&[0x2C, 0, 0, 0, 0, 1, 0, 1, 0, 0, 2, 0x40]);
    assert!(matches!(
        decode_gif(&builder.data),
        Err(GifError::Truncated { .. })
    ));

    // Missing colour table: no GCT flag and no local colour table.
    assert!(matches!(
        decode_gif(b"GIF89a\x01\x00\x01\x00\x00\x00\x00\x2C\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x00\x3B"),
        Err(GifError::InvalidImage(_))
    ));
}

#[test]
fn oversized_inputs_and_custom_limits_are_rejected() {
    assert_eq!(MAX_GIF_DIMENSION, 4096);
    assert_eq!(MAX_GIF_FRAMES, 2000);
    assert_eq!(MAX_GIF_DECODED_BYTES, 128 * 1024 * 1024);

    for (width, height) in [(4097u16, 1u16), (1, 4097), (5000, 5000)] {
        let mut builder = GifBuilder::new(width, height, &[RED, BLUE], 0);
        builder.add_image(0, 0, 1, 1, &[0], false, None);
        assert!(
            matches!(
                decode_gif(&builder.finish()),
                Err(GifError::LimitExceeded(_))
            ),
            "{width}x{height}"
        );
    }

    // 2001 one-pixel frames: 2000 are allowed, the 2001st exceeds the frame
    // limit before any frame data is stored.
    let mut builder = GifBuilder::new(1, 1, &[RED, BLUE], 0);
    for _ in 0..=MAX_GIF_FRAMES {
        builder.add_image(0, 0, 1, 1, &[0], false, None);
    }
    match decode_gif(&builder.finish()) {
        Err(GifError::LimitExceeded(message)) => assert!(message.contains("frame"), "{message}"),
        other => panic!("expected LimitExceeded, got {other:?}"),
    }

    // Custom limits reject before large allocations.
    let bytes = two_frame_gif(); // 2x2, two full-canvas frames = 32 RGBA bytes
    let exact = GifLimits {
        max_decoded_bytes: 2 * 2 * 4 * 2,
        ..GifLimits::default()
    };
    assert_eq!(
        decode_gif_with_limits(&bytes, exact).unwrap().frames.len(),
        2
    );
    let too_small = GifLimits {
        max_decoded_bytes: 2 * 2 * 4,
        ..GifLimits::default()
    };
    match decode_gif_with_limits(&bytes, too_small) {
        Err(GifError::LimitExceeded(message)) => assert!(message.contains("budget"), "{message}"),
        other => panic!("expected byte budget LimitExceeded, got {other:?}"),
    }
    let one_frame_allowed = GifLimits {
        max_frames: 1,
        ..GifLimits::default()
    };
    assert!(matches!(
        decode_gif_with_limits(&bytes, one_frame_allowed),
        Err(GifError::LimitExceeded(_))
    ));
    let narrow = GifLimits {
        max_width: 1,
        ..GifLimits::default()
    };
    assert!(matches!(
        decode_gif_with_limits(&bytes, narrow),
        Err(GifError::LimitExceeded(_))
    ));
}

#[test]
fn decode_gif_file_reports_io_and_parse_errors() {
    let dir = scratch_dir();
    let valid_path = dir.join(format!("gif_io_valid_{}.gif", std::process::id()));
    let corrupt_path = dir.join(format!("gif_io_corrupt_{}.gif", std::process::id()));
    let missing_path = dir.join(format!("gif_io_missing_{}.gif", std::process::id()));

    let bytes = two_frame_gif();
    std::fs::write(&valid_path, &bytes).expect("write valid fixture");
    assert_eq!(
        decode_gif_file(&valid_path).expect("decode file"),
        decode_gif(&bytes).expect("decode bytes")
    );

    std::fs::write(&corrupt_path, b"not a gif").expect("write corrupt fixture");
    assert_eq!(decode_gif_file(&corrupt_path), Err(GifError::InvalidHeader));

    assert!(matches!(
        decode_gif_file(&missing_path),
        Err(GifError::Io(_))
    ));

    let _ = std::fs::remove_file(&valid_path);
    let _ = std::fs::remove_file(&corrupt_path);
}
