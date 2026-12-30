//! Copies a model for a new building (`FIXMODEL`).

use super::*;

/// Options for [`fix_model`] (`FIXMODEL`, 53284–53355).
#[derive(Debug, Clone)]
pub struct ModelRequest {
    /// `$MODEL`: the model path stored in `Standard/IconFilename`-style
    /// `Object/Variations/Item/Filename`, e.g.
    /// `data/graphics/buildings/foo/bar.cfg`.  Slashes or backslashes.
    pub model_path: String,
    /// `GET2VAL` result used when generating a `<BuildBlocker>`.
    pub dimensions: ModelDimensions,
    /// `$CBTERRAINTYPE` selection `> 0`: replace the empty
    /// `<ADJUST_TO_TERRAIN_HEIGHT>` marker with `0` in the `.cfg`.
    pub zero_terrain_height: bool,
    /// `$GINSTALLFLAG = 2` (install + model tickbox): copy the whole model
    /// source folder (`DirCopy($SRCFOLDER, $DSTFOLDER, 1)`), not only the
    /// `.cfg`/`.ifo`.
    pub copy_graphics_folder: bool,
    /// Insert `<BuildBlocker>` into a `.ifo` that has none.  `CREATEMOD` only
    /// does this for editors other than Vehicle; [`build_mod`] applies that
    /// rule automatically.
    pub add_build_blocker: bool,
}

impl ModelRequest {
    /// Model request with the original defaults: 3×3 dimensions, no terrain
    /// change, `.cfg`+`.ifo` only, BuildBlocker inserted.
    pub fn new(model_path: impl Into<String>) -> Self {
        Self {
            model_path: model_path.into(),
            dimensions: ModelDimensions::default(),
            zero_terrain_height: false,
            copy_graphics_folder: false,
            add_build_blocker: true,
        }
    }
}

/// Result of [`fix_model`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ModelCopyReport {
    /// `$MODEL` value from the request.
    pub model_path: String,
    /// Destination of the `.cfg` inside the mod (when written).
    pub cfg_destination: Option<PathBuf>,
    /// Destination of the `.ifo` inside the mod (when written).
    pub ifo_destination: Option<PathBuf>,
    /// `.cfg` was written.
    pub copied_cfg: bool,
    /// `.ifo` was copied.
    pub copied_ifo: bool,
    /// The model source folder was copied (`GINSTALLFLAG = 2`).
    pub copied_graphics_folder: bool,
    /// Number of files copied from the model source folder.
    pub graphics_files_copied: usize,
    /// Number of `<ADJUST_TO_TERRAIN_HEIGHT>` markers set to `0`.
    pub terrain_height_zeroed: usize,
    /// A `<BuildBlocker>` was inserted into the `.ifo`.
    pub build_blocker_added: bool,
    /// Non-fatal problems (missing `.cfg`/`.ifo`, missing `</Info>`, ...).
    pub warnings: Vec<String>,
}

pub(super) fn replace_ascii_token(bytes: &mut Vec<u8>, from: &[u8], to: &[u8]) -> usize {
    let mut count = 0usize;
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index..].starts_with(from) {
            out.extend_from_slice(to);
            index += from.len();
            count += 1;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    if count > 0 {
        *bytes = out;
    }
    count
}

pub(super) fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

pub(super) fn build_blocker_block(dimensions: ModelDimensions, newline: &str) -> String {
    let half_width = dimensions.width / 2.0;
    let half_height = dimensions.height / 2.0;
    let positions = [
        (half_width, half_height),
        (-half_width, half_height),
        (-half_width, -half_height),
        (half_width, -half_height),
    ];
    let mut lines = vec!["  <BuildBlocker>".to_owned()];
    for (xf, zf) in positions {
        lines.push("    <Position>".to_owned());
        lines.push(format!(
            "      <xf>{}</xf>",
            ModelDimensions::format_value(xf)
        ));
        lines.push(format!(
            "      <zf>{}</zf>",
            ModelDimensions::format_value(zf)
        ));
        lines.push("    </Position>".to_owned());
    }
    lines.push("  </BuildBlocker>".to_owned());
    lines.join(newline)
}

/// Insert the generated `<BuildBlocker>` block before the first `</Info>` in
/// `.ifo` bytes.  Returns `Ok(false)` (with a warning added by the caller) when
/// there is no `</Info>`.  Everything after `</Info>` is preserved, unlike the
/// original which dropped it.
pub(super) fn insert_build_blocker(bytes: &mut Vec<u8>, dimensions: ModelDimensions) -> bool {
    let Some(info_close) = find_subslice(bytes, b"</Info>") else {
        return false;
    };
    let newline = if find_subslice(bytes, b"\r\n").is_some() {
        "\r\n"
    } else {
        "\n"
    };
    // If `</Info>` sits on its own line, insert at the start of that line.
    let line_start = bytes[..info_close]
        .iter()
        .rposition(|&byte| byte == b'\n')
        .map_or(0, |position| position + 1);
    let insertion_point = if bytes[line_start..info_close]
        .iter()
        .all(|&byte| byte == b' ' || byte == b'\t')
    {
        line_start
    } else {
        info_close
    };
    let block = build_blocker_block(dimensions, newline);
    let mut insertion = block.into_bytes();
    insertion.extend_from_slice(newline.as_bytes());
    bytes.splice(insertion_point..insertion_point, insertion);
    true
}

/// `FIXMODEL($MODELSTRING, $MODNAME)` (53284–53355): copy the model `.cfg`
/// (optionally zeroing the terrain-height marker) and `.ifo` (optionally
/// inserting a `<BuildBlocker>`) from `app/modgraphics/...` into the new mod
/// folder, and optionally copy the whole model folder (`GINSTALLFLAG = 2`).
///
/// `editor` matters for the BuildBlocker rule: the original only inserts it
/// when `$APPMODE <> $APPMODE_VEHICLE`; [`fix_model`] applies
/// `model.add_build_blocker && editor != Vehicle`.
///
/// Deviations are listed in the module docs (deviation 5): no empty `.cfg` on a
/// missing source, encoding/BOM of the model files preserved, indentation of
/// the replaced terrain marker kept, trailing `.ifo` lines kept, warnings for
/// missing inputs.  A missing model never aborts the export (the original
/// returned `$MODNAME` silently); the warnings are returned in the report and
/// added to [`ExportResult::warnings`] by [`build_mod`].
pub fn fix_model(
    layout: &ExportLayout,
    mod_dir: &Path,
    model: &ModelRequest,
    editor: LegacyEditor,
) -> Result<ModelCopyReport, ExportError> {
    let mut report = ModelCopyReport {
        model_path: model.model_path.clone(),
        ..ModelCopyReport::default()
    };
    let normalized = model.model_path.trim().replace('\\', "/");
    if normalized.is_empty() {
        report
            .warnings
            .push("model path is empty; model not copied".to_owned());
        return Ok(report);
    }
    let destination_relative = safe_relative(&normalized, &normalized)?;
    let destination_cfg = mod_dir.join(destination_relative.as_path());
    let source_relative_raw = normalized.replace("modgraphics", "graphics");
    let source_relative = match SafeRelativePath::parse(&source_relative_raw) {
        Ok(path) => path,
        Err(reason) => {
            report.warnings.push(format!(
                "model source path {normalized:?} resolves to unsafe path {source_relative_raw:?}: {reason}"
            ));
            return Ok(report);
        }
    };
    let source_cfg = layout
        .model_source_dir
        .clone()
        .unwrap_or_else(|| layout.modgraphics_dir())
        .join(source_relative.as_path());
    report.cfg_destination = Some(destination_cfg.clone());

    // 1. Optional graphics-folder copy (GINSTALLFLAG = 2).
    if model.copy_graphics_folder {
        let source_folder = source_cfg.parent().map(Path::to_path_buf);
        let destination_folder = destination_cfg.parent().map(Path::to_path_buf);
        match (source_folder, destination_folder) {
            (Some(source_folder), Some(destination_folder)) if source_folder.is_dir() => {
                report.graphics_files_copied =
                    copy_directory_tree(&source_folder, &destination_folder, &mut report.warnings)?;
                report.copied_graphics_folder = true;
            }
            _ => report.warnings.push(format!(
                "model graphics folder for {} was not found; only the .cfg/.ifo are copied",
                source_cfg.display()
            )),
        }
    }

    // 2. .cfg (terrain marker replacement).
    let cfg_bytes = match fs::read(&source_cfg) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            report.warnings.push(format!(
                "model source file is missing: {}; model not copied",
                source_cfg.display()
            ));
            return Ok(report);
        }
        Err(error) => return Err(io_error(&source_cfg, error)),
    };
    let mut cfg = cfg_bytes;
    if model.zero_terrain_height {
        let mut replaced = 0usize;
        for marker in [
            "<ADJUST_TO_TERRAIN_HEIGHT>",
            "<ADJUST_TO_TERRAIN_HEIGHT/>",
            "<ADJUST_TO_TERRAIN_HEIGHT />",
        ] {
            replaced += replace_ascii_token(
                &mut cfg,
                marker.as_bytes(),
                b"<ADJUST_TO_TERRAIN_HEIGHT>0</ADJUST_TO_TERRAIN_HEIGHT>",
            );
        }
        report.terrain_height_zeroed = replaced;
        if replaced == 0 {
            report.warnings.push(format!(
                "terrain height requested but no empty <ADJUST_TO_TERRAIN_HEIGHT> marker was found in {}",
                source_cfg.display()
            ));
        }
    }
    write_atomic(&destination_cfg, &cfg)?;
    report.copied_cfg = true;

    // 3. .ifo (copy + optional BuildBlocker).
    if !source_cfg
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("cfg"))
    {
        report.warnings.push(format!(
            "model file {} does not end in .cfg; no .ifo was copied",
            source_cfg.display()
        ));
        return Ok(report);
    }
    let source_ifo = source_cfg.with_extension("ifo");
    let destination_ifo = destination_cfg.with_extension("ifo");
    report.ifo_destination = Some(destination_ifo.clone());
    let ifo_bytes = match fs::read(&source_ifo) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            report.warnings.push(format!(
                "model .ifo is missing: {}; .cfg copied without .ifo",
                source_ifo.display()
            ));
            return Ok(report);
        }
        Err(error) => return Err(io_error(&source_ifo, error)),
    };
    let mut ifo = ifo_bytes;
    if model.add_build_blocker
        && editor != LegacyEditor::Vehicle
        && find_subslice(&ifo, b"<BuildBlocker").is_none()
    {
        if insert_build_blocker(&mut ifo, model.dimensions) {
            report.build_blocker_added = true;
        } else {
            report.warnings.push(format!(
                "model .ifo {} has no </Info>; BuildBlocker was not inserted",
                source_ifo.display()
            ));
        }
    }
    write_atomic(&destination_ifo, &ifo)?;
    report.copied_ifo = true;
    Ok(report)
}
