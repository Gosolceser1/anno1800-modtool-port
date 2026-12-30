//! Pure-Rust GIF87a/GIF89a decoder used by the F05 `TITLESPLASH` animated
//! wheel (`_GUICtrlCreateGif($APPRES & "wheel.gif", "", 298, 425)`,
//! `AssetEditor.decoded.au3` 43312).
//!
//! The crate's `image` dependency is built with `bmp`/`jpeg`/`png` only, so the
//! GIF reader is implemented here without additional dependencies (matching the
//! pure-Rust policy of the port).
//!
//! # Supported GIF features
//!
//! * `GIF87a` and `GIF89a` headers, logical screen descriptor, global colour
//!   table (up to 256 RGB entries), background colour index.
//! * Extensions: Graphic Control Extension (frame delay, transparent colour
//!   index, disposal method), `NETSCAPE2.0` / `ANIMEXTS1.0` application
//!   extension (loop count), Comment / Plain Text / unknown extensions (their
//!   sub-block chains are skipped; a pending GCE is consumed by a plain-text
//!   block like the GIF89a specification requires).
//! * Image descriptors with optional local colour table, frame rectangle and
//!   Adam7-like GIF interlacing (four passes: rows 0/8, 4/8, 2/4, 1/2).
//! * Variable-width LZW decompression (2..=8 bit minimum code size, clear/end
//!   codes, code-width growth up to 12 bits, table-full handling, sub-block
//!   chains split anywhere, including LZW codes spanning sub-blocks).
//! * Full-canvas RGBA frame compositing: every [`GifFrame::rgba`] is
//!   `width * height * 4` bytes (logical screen size, row-major, straight
//!   alpha `0` or `255`). Disposal methods: `0`/`1` keep the canvas, `2`
//!   clears the frame rectangle to transparent `[0, 0, 0, 0]`, `3` restores
//!   the canvas snapshot taken before the frame was drawn; reserved values
//!   `4..=7` are treated like `0` (none). Transparent pixels leave the
//!   underlying canvas untouched.
//!
//! # Loop count
//!
//! [`GifImage::loop_count`] is the raw 16-bit value of the `NETSCAPE2.0`
//! block: `None` when the block is absent (play once), `Some(0)` for endless
//! looping, `Some(n)` for `n` *additional* repetitions after the first play
//! (`n + 1` passes total), which is how browsers and GDI+ interpret the field.
//!
//! # Deviations / limits
//!
//! * Disposal method 2 clears to transparent rather than to the logical
//!   screen background colour index (modern browser behaviour); the raw
//!   background index and its palette colour are exposed as
//!   [`GifImage::background`] / [`GifImage::background_rgba`] so callers can
//!   choose a matte.
//! * Frame delays are reported verbatim from the GCE in milliseconds
//!   (`centiseconds * 10`, `0` when no GCE is present). The 20 ms minimum
//!   delay applied by the original `_GUICtrlCreateGif` playback thread
//!   (AutoIt 37776–37777) is a presentation concern and lives in
//!   [`crate::overlay_ui`], not in the decoder.
//! * The trailer (`0x3B`) is required; trailing bytes after it are ignored.
//!   Truncated sub-blocks, missing end codes, short/overlong LZW output,
//!   out-of-range colour indices, image rectangles outside the logical
//!   screen and malformed extension blocks are reported as [`GifError`].
//! * Allocation guards ([`GifLimits`], [`decode_gif_with_limits`]): default
//!   limits are at most 4096×4096 pixels, at most 2000 frames and at most
//!   128 MiB of stored full-canvas RGBA frame data (the transient canvas and
//!   disposal-3 snapshot add at most two more canvas buffers). All size
//!   arithmetic is checked; oversized/malicious inputs fail with
//!   [`GifError::LimitExceeded`] before large allocations.

use std::fmt;
use std::path::Path;

/// Maximum logical-screen / frame dimension accepted by the default limits.
pub const MAX_GIF_DIMENSION: u32 = 4096;
/// Maximum number of frames accepted by the default limits.
pub const MAX_GIF_FRAMES: usize = 2000;
/// Maximum total stored full-canvas RGBA bytes accepted by the default limits
/// (128 MiB).
pub const MAX_GIF_DECODED_BYTES: usize = 128 * 1024 * 1024;

/// Resource bounds for [`decode_gif_with_limits`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GifLimits {
    /// Maximum logical-screen and image-descriptor width.
    pub max_width: u32,
    /// Maximum logical-screen and image-descriptor height.
    pub max_height: u32,
    /// Maximum number of image frames.
    pub max_frames: usize,
    /// Maximum total stored RGBA bytes (`sum(width * height * 4)` over all
    /// decoded frames) and maximum compressed LZW bytes collected per frame.
    pub max_decoded_bytes: usize,
}

impl Default for GifLimits {
    fn default() -> Self {
        Self {
            max_width: MAX_GIF_DIMENSION,
            max_height: MAX_GIF_DIMENSION,
            max_frames: MAX_GIF_FRAMES,
            max_decoded_bytes: MAX_GIF_DECODED_BYTES,
        }
    }
}

/// Error returned by [`decode_gif`], [`decode_gif_with_limits`] and
/// [`decode_gif_file`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GifError {
    /// File-system read failure from [`decode_gif_file`].
    Io(String),
    /// Missing or unknown signature (only `GIF87a` / `GIF89a` are accepted).
    InvalidHeader,
    /// Input ended before a required structure was complete.
    Truncated {
        /// What was being read when the end of input was reached.
        context: &'static str,
    },
    /// Unknown top-level block introducer.
    InvalidBlock {
        /// Byte offset of the introducer in the input.
        offset: usize,
        /// The unexpected byte.
        byte: u8,
    },
    /// Malformed extension (for example a GCE with a block size other than 4
    /// or a missing terminator).
    MalformedExtension(&'static str),
    /// Resource limit exceeded (dimensions, frame count, byte budget).
    LimitExceeded(String),
    /// Invalid logical screen or image descriptor (zero size, rectangle
    /// outside the screen, missing colour table, out-of-range colour index).
    InvalidImage(&'static str),
    /// Invalid LZW stream (minimum code size, code sequence or output size).
    InvalidLzw(String),
    /// No image frames were found before the trailer.
    NoFrames,
}

impl fmt::Display for GifError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GifError::Io(message) => write!(f, "GIF I/O error: {message}"),
            GifError::InvalidHeader => {
                write!(f, "not a GIF87a/GIF89a stream (invalid signature)")
            }
            GifError::Truncated { context } => {
                write!(f, "truncated GIF while reading {context}")
            }
            GifError::InvalidBlock { offset, byte } => {
                write!(f, "invalid GIF block 0x{byte:02X} at offset {offset}")
            }
            GifError::MalformedExtension(reason) => {
                write!(f, "malformed GIF extension: {reason}")
            }
            GifError::LimitExceeded(reason) => write!(f, "GIF limit exceeded: {reason}"),
            GifError::InvalidImage(reason) => write!(f, "invalid GIF image: {reason}"),
            GifError::InvalidLzw(reason) => write!(f, "invalid GIF LZW data: {reason}"),
            GifError::NoFrames => write!(f, "GIF contains no image frames"),
        }
    }
}

impl std::error::Error for GifError {}

impl From<std::io::Error> for GifError {
    fn from(error: std::io::Error) -> Self {
        GifError::Io(error.to_string())
    }
}

/// One decoded GIF frame, composited onto the full logical screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GifFrame {
    /// Frame delay from the Graphic Control Extension in milliseconds
    /// (`centiseconds * 10`); `0` when the frame has no GCE.
    pub delay_ms: u32,
    /// Raw disposal method (`0..=7`, from the GCE; `0` without GCE).
    pub disposal: u8,
    /// Left edge of the image descriptor rectangle within the logical screen.
    pub left: u32,
    /// Top edge of the image descriptor rectangle within the logical screen.
    pub top: u32,
    /// Width of the image descriptor rectangle.
    pub w: u32,
    /// Height of the image descriptor rectangle.
    pub h: u32,
    /// Transparent colour index declared by the GCE, if any.
    pub transparent_index: Option<u8>,
    /// Whether the image data was stored interlaced.
    pub interlaced: bool,
    /// Full-canvas composited RGBA pixels: `width * height * 4` bytes,
    /// row-major, straight alpha (`0` transparent, `255` opaque).
    pub rgba: Vec<u8>,
}

/// A fully decoded GIF animation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GifImage {
    /// Logical screen width in pixels.
    pub width: u32,
    /// Logical screen height in pixels.
    pub height: u32,
    /// Decoded frames in playback order.
    pub frames: Vec<GifFrame>,
    /// Raw `NETSCAPE2.0`/`ANIMEXTS1.0` loop count: `None` = no block (play
    /// once), `Some(0)` = forever, `Some(n)` = `n` additional repetitions
    /// (`n + 1` passes total).
    pub loop_count: Option<u16>,
    /// Logical screen background colour index.
    pub background: u8,
    /// RGB of [`GifImage::background`] in the global colour table, if the
    /// table exists and the index is in range.
    pub background_rgba: Option<[u8; 3]>,
}

impl GifImage {
    /// Convenience: a full-canvas `image::RgbaImage` of one decoded frame.
    pub fn frame_image(&self, index: usize) -> Option<image::RgbaImage> {
        let frame = self.frames.get(index)?;
        image::RgbaImage::from_raw(self.width, self.height, frame.rgba.clone())
    }
}

/// Decode a GIF87a/GIF89a byte stream with the default [`GifLimits`].
pub fn decode_gif(bytes: &[u8]) -> Result<GifImage, GifError> {
    decode_gif_with_limits(bytes, GifLimits::default())
}

/// Decode a GIF87a/GIF89a file with the default [`GifLimits`].
pub fn decode_gif_file(path: &Path) -> Result<GifImage, GifError> {
    let bytes = std::fs::read(path)?;
    decode_gif(&bytes)
}

/// Decode a GIF87a/GIF89a byte stream with explicit resource bounds.
pub fn decode_gif_with_limits(bytes: &[u8], limits: GifLimits) -> Result<GifImage, GifError> {
    let mut reader = Reader::new(bytes);
    let header = reader.read_exact(6, "GIF header")?;
    if header != b"GIF87a" && header != b"GIF89a" {
        return Err(GifError::InvalidHeader);
    }
    let width = u32::from(reader.read_u16("logical screen width")?);
    let height = u32::from(reader.read_u16("logical screen height")?);
    if width == 0 || height == 0 {
        return Err(GifError::InvalidImage(
            "logical screen has zero width or height",
        ));
    }
    if width > limits.max_width || height > limits.max_height {
        return Err(GifError::LimitExceeded(format!(
            "logical screen {width}x{height} exceeds the {}x{} limit",
            limits.max_width, limits.max_height
        )));
    }
    let screen_pixels = (width as usize)
        .checked_mul(height as usize)
        .ok_or_else(|| GifError::LimitExceeded("logical screen pixel count overflow".into()))?;
    let canvas_bytes = screen_pixels
        .checked_mul(4)
        .ok_or_else(|| GifError::LimitExceeded("logical screen byte size overflow".into()))?;
    if canvas_bytes > limits.max_decoded_bytes {
        return Err(GifError::LimitExceeded(format!(
            "logical screen {width}x{height} needs {canvas_bytes} RGBA bytes, budget is {}",
            limits.max_decoded_bytes
        )));
    }
    let packed = reader.read_u8("logical screen flags")?;
    let background = reader.read_u8("background colour index")?;
    let _aspect_ratio = reader.read_u8("pixel aspect ratio")?;

    let global_palette = if packed & 0x80 != 0 {
        let entries = 1usize << ((packed & 0x07) + 1);
        Some(read_color_table(&mut reader, entries)?)
    } else {
        None
    };
    let background_rgba = global_palette
        .as_ref()
        .and_then(|palette| palette.get(background as usize).copied());

    let mut canvas = vec![0u8; canvas_bytes];
    let mut frames: Vec<GifFrame> = Vec::new();
    let mut stored_frame_bytes: usize = 0;
    let mut pending_gce: Option<GraphicControl> = None;
    let mut loop_count: Option<u16> = None;

    loop {
        let offset = reader.pos;
        let Some(introducer) = reader.read_u8_option() else {
            return Err(GifError::Truncated {
                context: "GIF trailer (0x3B)",
            });
        };
        match introducer {
            0x3B => break,
            0x21 => {
                let label = reader.read_u8("extension label")?;
                match label {
                    0xF9 => {
                        pending_gce = Some(read_graphic_control(&mut reader)?);
                    }
                    0xFF => {
                        read_application_extension(&mut reader, &mut loop_count)?;
                    }
                    0x01 => {
                        // Plain Text Extension is a graphic rendering block: it
                        // consumes the pending GCE and has no image to keep.
                        reader.skip_sub_blocks("plain text extension")?;
                        pending_gce = None;
                    }
                    _ => {
                        // Comment (0xFE) and unknown extensions are skipped.
                        reader.skip_sub_blocks("comment/unknown extension")?;
                    }
                }
            }
            0x2C => {
                if frames.len() >= limits.max_frames {
                    return Err(GifError::LimitExceeded(format!(
                        "frame count exceeds the {} frame limit",
                        limits.max_frames
                    )));
                }
                let left = u32::from(reader.read_u16("image left")?);
                let top = u32::from(reader.read_u16("image top")?);
                let frame_w = u32::from(reader.read_u16("image width")?);
                let frame_h = u32::from(reader.read_u16("image height")?);
                if frame_w == 0 || frame_h == 0 {
                    return Err(GifError::InvalidImage(
                        "image descriptor has zero width or height",
                    ));
                }
                if left + frame_w > width || top + frame_h > height {
                    return Err(GifError::InvalidImage(
                        "image rectangle lies outside the logical screen",
                    ));
                }
                let flags = reader.read_u8("image descriptor flags")?;
                let interlaced = flags & 0x40 != 0;
                let local_palette = if flags & 0x80 != 0 {
                    let entries = 1usize << ((flags & 0x07) + 1);
                    Some(read_color_table(&mut reader, entries)?)
                } else {
                    None
                };
                let min_code_size = reader.read_u8("LZW minimum code size")?;
                let mut lzw_data = Vec::new();
                reader.read_sub_blocks_into(
                    &mut lzw_data,
                    limits.max_decoded_bytes,
                    "image LZW data",
                )?;

                let palette = local_palette
                    .as_deref()
                    .or(global_palette.as_deref())
                    .ok_or(GifError::InvalidImage("image has no colour table"))?;

                let next_stored =
                    stored_frame_bytes
                        .checked_add(canvas_bytes)
                        .ok_or_else(|| {
                            GifError::LimitExceeded("decoded frame byte count overflow".into())
                        })?;
                if next_stored > limits.max_decoded_bytes {
                    return Err(GifError::LimitExceeded(format!(
                        "decoded frame data exceeds the {} byte budget",
                        limits.max_decoded_bytes
                    )));
                }

                let frame_pixels = (frame_w as usize)
                    .checked_mul(frame_h as usize)
                    .ok_or(GifError::InvalidImage("frame pixel count overflow"))?;
                let indices = lzw_decode(min_code_size, &lzw_data, frame_pixels)?;
                let gce = pending_gce.take().unwrap_or_default();
                // Disposal 3 restores the canvas after this frame is emitted:
                // snapshot the canvas before drawing.
                let snapshot = if gce.disposal == 3 {
                    Some(canvas.clone())
                } else {
                    None
                };
                draw_frame(
                    &mut canvas,
                    width,
                    palette,
                    &indices,
                    left as usize,
                    top as usize,
                    frame_w as usize,
                    frame_h as usize,
                    interlaced,
                    gce.transparent_index,
                )?;

                frames.push(GifFrame {
                    delay_ms: gce.delay_ms,
                    disposal: gce.disposal,
                    left,
                    top,
                    w: frame_w,
                    h: frame_h,
                    transparent_index: gce.transparent_index,
                    interlaced,
                    rgba: canvas.clone(),
                });
                stored_frame_bytes = next_stored;

                match gce.disposal {
                    2 => clear_rect(
                        &mut canvas,
                        width as usize,
                        left as usize,
                        top as usize,
                        frame_w as usize,
                        frame_h as usize,
                    ),
                    3 => {
                        if let Some(previous) = snapshot {
                            canvas = previous;
                        }
                    }
                    _ => {}
                }
            }
            other => {
                return Err(GifError::InvalidBlock {
                    offset,
                    byte: other,
                });
            }
        }
    }

    if frames.is_empty() {
        return Err(GifError::NoFrames);
    }
    Ok(GifImage {
        width,
        height,
        frames,
        loop_count,
        background,
        background_rgba,
    })
}

// ---------------------------------------------------------------------------
// Byte reader and block parsers
// ---------------------------------------------------------------------------

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn read_u8_option(&mut self) -> Option<u8> {
        let byte = *self.data.get(self.pos)?;
        self.pos += 1;
        Some(byte)
    }

    fn read_u8(&mut self, context: &'static str) -> Result<u8, GifError> {
        self.read_u8_option().ok_or(GifError::Truncated { context })
    }

    fn read_u16(&mut self, context: &'static str) -> Result<u16, GifError> {
        let bytes = self.read_exact(2, context)?;
        Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    fn read_exact(&mut self, len: usize, context: &'static str) -> Result<&'a [u8], GifError> {
        let end = self
            .pos
            .checked_add(len)
            .ok_or(GifError::Truncated { context })?;
        if end > self.data.len() {
            return Err(GifError::Truncated { context });
        }
        let slice = &self.data[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn read_sub_blocks_into(
        &mut self,
        out: &mut Vec<u8>,
        limit: usize,
        context: &'static str,
    ) -> Result<(), GifError> {
        loop {
            let len = self.read_u8(context)? as usize;
            if len == 0 {
                return Ok(());
            }
            let chunk = self.read_exact(len, context)?;
            let next_len = out
                .len()
                .checked_add(chunk.len())
                .ok_or_else(|| GifError::LimitExceeded(format!("{context} size overflow")))?;
            if next_len > limit {
                return Err(GifError::LimitExceeded(format!(
                    "{context} exceeds the {limit} byte limit"
                )));
            }
            out.extend_from_slice(chunk);
        }
    }

    fn skip_sub_blocks(&mut self, context: &'static str) -> Result<(), GifError> {
        loop {
            let len = self.read_u8(context)? as usize;
            if len == 0 {
                return Ok(());
            }
            self.read_exact(len, context)?;
        }
    }
}

fn read_color_table(reader: &mut Reader, entries: usize) -> Result<Vec<[u8; 3]>, GifError> {
    let bytes = reader.read_exact(entries * 3, "colour table")?;
    Ok(bytes
        .as_chunks::<3>()
        .0
        .iter()
        .map(|chunk| [chunk[0], chunk[1], chunk[2]])
        .collect())
}

#[derive(Debug, Clone, Copy, Default)]
struct GraphicControl {
    delay_ms: u32,
    disposal: u8,
    transparent_index: Option<u8>,
}

fn read_graphic_control(reader: &mut Reader) -> Result<GraphicControl, GifError> {
    let block_size = reader.read_u8("graphic control extension size")?;
    if block_size != 4 {
        return Err(GifError::MalformedExtension(
            "graphic control extension block size must be 4",
        ));
    }
    let packed = reader.read_u8("graphic control flags")?;
    let delay_cs = reader.read_u16("graphic control delay")?;
    let transparent = reader.read_u8("graphic control transparent index")?;
    let terminator = reader.read_u8("graphic control terminator")?;
    if terminator != 0 {
        return Err(GifError::MalformedExtension(
            "graphic control extension is missing its 0 terminator",
        ));
    }
    Ok(GraphicControl {
        delay_ms: u32::from(delay_cs) * 10,
        disposal: (packed >> 2) & 0x07,
        transparent_index: (packed & 0x01 != 0).then_some(transparent),
    })
}

fn read_application_extension(
    reader: &mut Reader,
    loop_count: &mut Option<u16>,
) -> Result<(), GifError> {
    let first_len = reader.read_u8("application extension size")? as usize;
    if first_len == 0 {
        return Ok(());
    }
    let identifier = reader.read_exact(first_len, "application extension identifier")?;
    let netscape =
        first_len == 11 && (identifier == b"NETSCAPE2.0" || identifier == b"ANIMEXTS1.0");
    loop {
        let len = reader.read_u8("application extension sub-block")? as usize;
        if len == 0 {
            return Ok(());
        }
        let chunk = reader.read_exact(len, "application extension sub-block")?;
        if netscape && len >= 3 && chunk[0] == 1 {
            *loop_count = Some(u16::from_le_bytes([chunk[1], chunk[2]]));
        }
    }
}

// ---------------------------------------------------------------------------
// Frame compositing helpers
// ---------------------------------------------------------------------------

fn interlaced_rows(height: usize) -> Vec<usize> {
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

fn clear_rect(canvas: &mut [u8], screen_w: usize, left: usize, top: usize, w: usize, h: usize) {
    for y in top..top + h {
        let start = (y * screen_w + left) * 4;
        let end = start + w * 4;
        canvas[start..end].fill(0);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_frame(
    canvas: &mut [u8],
    screen_w: u32,
    palette: &[[u8; 3]],
    indices: &[u8],
    left: usize,
    top: usize,
    w: usize,
    h: usize,
    interlaced: bool,
    transparent_index: Option<u8>,
) -> Result<(), GifError> {
    let row_map = interlaced.then(|| interlaced_rows(h));
    let screen_w = screen_w as usize;
    for source_row in 0..h {
        let target_row = match &row_map {
            Some(map) => map[source_row],
            None => source_row,
        };
        let source_base = source_row * w;
        let target_base = ((top + target_row) * screen_w + left) * 4;
        for x in 0..w {
            let index = indices[source_base + x];
            if transparent_index == Some(index) {
                continue;
            }
            let Some(rgb) = palette.get(index as usize) else {
                return Err(GifError::InvalidImage(
                    "colour index outside the active colour table",
                ));
            };
            let dst = target_base + x * 4;
            canvas[dst] = rgb[0];
            canvas[dst + 1] = rgb[1];
            canvas[dst + 2] = rgb[2];
            canvas[dst + 3] = 255;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// LZW decompression
// ---------------------------------------------------------------------------

fn lzw_decode(min_code_size: u8, data: &[u8], expected_len: usize) -> Result<Vec<u8>, GifError> {
    if !(2..=8).contains(&min_code_size) {
        return Err(GifError::InvalidLzw(format!(
            "minimum code size {min_code_size} is outside 2..=8"
        )));
    }
    let clear = 1u16 << min_code_size;
    let end = clear + 1;
    let mut prefix = [0u16; 4096];
    let mut suffix = [0u8; 4096];
    let mut first = [0u8; 4096];
    for entry in 0..clear as usize {
        suffix[entry] = entry as u8;
        first[entry] = entry as u8;
    }
    let mut output = Vec::with_capacity(expected_len.min(64 * 1024));
    let mut code_size = min_code_size + 1;
    let mut next_code = end + 1;
    let mut previous: Option<u16> = None;
    let mut bit_pos: usize = 0;
    let total_bits = data
        .len()
        .checked_mul(8)
        .ok_or_else(|| GifError::InvalidLzw("LZW bit length overflow".into()))?;
    let mut stack = Vec::with_capacity(4096);

    loop {
        let Some(code) = read_lzw_code(data, &mut bit_pos, total_bits, code_size) else {
            return Err(GifError::Truncated {
                context: "LZW stream (missing end code)",
            });
        };
        if code == clear {
            code_size = min_code_size + 1;
            next_code = end + 1;
            previous = None;
            continue;
        }
        if code == end {
            break;
        }
        let Some(prev_code) = previous else {
            if code >= clear {
                return Err(GifError::InvalidLzw(format!(
                    "first code {code} after clear is not a literal"
                )));
            }
            if output.len() >= expected_len {
                return Err(GifError::InvalidLzw(format!(
                    "LZW output exceeds the expected {expected_len} pixels"
                )));
            }
            output.push(code as u8);
            previous = Some(code);
            continue;
        };

        if code > next_code {
            return Err(GifError::InvalidLzw(format!(
                "code {code} is beyond the next dictionary entry {next_code}"
            )));
        }
        let is_special = code == next_code;
        let current_first = if is_special {
            first[prev_code as usize]
        } else if code < clear {
            code as u8
        } else {
            first[code as usize]
        };
        if next_code < 4096 {
            let slot = next_code as usize;
            prefix[slot] = prev_code;
            suffix[slot] = current_first;
            first[slot] = first[prev_code as usize];
            next_code += 1;
            if next_code == (1u16 << code_size) && code_size < 12 {
                code_size += 1;
            }
        } else if is_special {
            return Err(GifError::InvalidLzw(
                "code equals next dictionary entry while the table is full".into(),
            ));
        }

        stack.clear();
        let mut walk = code;
        loop {
            if walk < clear {
                stack.push(walk as u8);
                break;
            }
            if walk >= next_code || walk >= 4096 {
                return Err(GifError::InvalidLzw(format!(
                    "dictionary chain references invalid code {walk}"
                )));
            }
            stack.push(suffix[walk as usize]);
            walk = prefix[walk as usize];
            if stack.len() > 4096 {
                return Err(GifError::InvalidLzw(
                    "dictionary chain exceeds the maximum LZW string length".into(),
                ));
            }
        }
        for &byte in stack.iter().rev() {
            if output.len() >= expected_len {
                return Err(GifError::InvalidLzw(format!(
                    "LZW output exceeds the expected {expected_len} pixels"
                )));
            }
            output.push(byte);
        }
        previous = Some(code);
    }

    if output.len() != expected_len {
        return Err(GifError::InvalidLzw(format!(
            "LZW stream produced {} pixels, expected {expected_len}",
            output.len()
        )));
    }
    Ok(output)
}

fn read_lzw_code(
    data: &[u8],
    bit_pos: &mut usize,
    total_bits: usize,
    code_size: u8,
) -> Option<u16> {
    let width = code_size as usize;
    if *bit_pos + width > total_bits {
        return None;
    }
    let mut code = 0u16;
    let mut bits_left = width;
    let mut pos = *bit_pos;
    let mut shift = 0u32;
    while bits_left > 0 {
        let byte = data[pos / 8];
        let bit_in_byte = pos % 8;
        let available = 8 - bit_in_byte;
        let take = available.min(bits_left);
        let mask = ((1u32 << take) - 1) as u8;
        let chunk = (byte >> bit_in_byte) & mask;
        code |= u16::from(chunk) << shift;
        shift += take as u32;
        bits_left -= take;
        pos += take;
    }
    *bit_pos += width;
    Some(code)
}
