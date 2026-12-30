//! Pure-Rust DDS → RGBA/PNG decoding for icons and other game textures.
//!
//! The bundled DDS files are DX10-header BC7 texture arrays/mip chains; the
//! game also ships BC1/BC4/BC5 formats. `image_dds` handles those decoders and
//! `image` provides PNG output, so no `texconv.exe` process is needed.

use std::io::{Cursor, Read};

use image_dds::ddsfile::Dds;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DdsError {
    #[error("invalid DDS header: {0}")]
    Parse(String),
    #[error("cannot decode DDS mip {mipmap}: {reason}")]
    Decode { mipmap: u32, reason: String },
    #[error("cannot encode PNG: {0}")]
    Png(String),
}

pub fn decode_dds_png(bytes: &[u8], mipmap: u32) -> Result<Vec<u8>, DdsError> {
    let image = decode_dds_rgba(bytes, mipmap)?;
    let mut png = Vec::new();
    image
        .write_to(
            &mut Cursor::new(&mut png),
            image_dds::image::ImageFormat::Png,
        )
        .map_err(|error| DdsError::Png(error.to_string()))?;
    Ok(png)
}

pub fn decode_dds_rgba(bytes: &[u8], mipmap: u32) -> Result<image_dds::image::RgbaImage, DdsError> {
    let mut cursor = Cursor::new(bytes);
    let mut magic = [0u8; 4];
    cursor
        .read_exact(&mut magic)
        .map_err(|error| DdsError::Parse(error.to_string()))?;
    if &magic != b"DDS " {
        return Err(DdsError::Parse("missing DDS signature".into()));
    }
    cursor.set_position(0);
    let dds = Dds::read(&mut cursor).map_err(|error| DdsError::Parse(error.to_string()))?;
    image_dds::image_from_dds(&dds, mipmap).map_err(|error| DdsError::Decode {
        mipmap,
        reason: error.to_string(),
    })
}
