//! Output helpers: atomic file writes and single-line text rendering.

use std::fs;
use std::io::Write;
use std::path::Path;

use anyhow::{Context, Result, anyhow};
use tempfile::NamedTempFile;

pub(crate) fn one_line(text: &str) -> String {
    text.replace(['\t', '\r', '\n'], " ")
}

pub(crate) fn write_output(path: &Path, bytes: &[u8], overwrite: bool) -> Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let mut temp = NamedTempFile::new_in(parent)?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    if overwrite {
        temp.persist(path)
            .map_err(|error| anyhow!(error.error))
            .with_context(|| format!("cannot replace {}", path.display()))?;
    } else {
        temp.persist_noclobber(path)
            .map_err(|error| anyhow!(error.error))
            .with_context(|| format!("refusing to overwrite {}", path.display()))?;
    }
    Ok(())
}
