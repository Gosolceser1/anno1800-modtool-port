//! `dds` command handler: decode DDS textures to PNG in-process.

use std::fs;

use anyhow::{Context, Result};

use crate::cli::{DdsArgs, DdsCommand};
use crate::support::output::write_output;

pub(crate) fn run(args: &DdsArgs) -> Result<()> {
    match &args.command {
        DdsCommand::ToPng {
            file,
            out,
            mipmap,
            overwrite,
        } => {
            let input =
                fs::read(file).with_context(|| format!("cannot read DDS {}", file.display()))?;
            let png = modtool_formats::dds::decode_dds_png(&input, *mipmap)
                .with_context(|| format!("cannot decode DDS {}", file.display()))?;
            write_output(out, &png, *overwrite)
                .with_context(|| format!("cannot write PNG {}", out.display()))?;
            println!("wrote {} ({} bytes)", out.display(), png.len());
        }
    }
    Ok(())
}
