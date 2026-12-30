//! Saving Docklands as a mod and loading it again.

use super::*;

/// Outcome of packing the working folder into a mod directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackOutcome {
    /// Source XML file names packed into the combined `assets.xml`.
    pub files: Vec<String>,
    /// Number of copied data files.
    pub data_files: usize,
    /// Written combined `assets.xml`.
    pub assets_path: PathBuf,
}

/// One `<ModOps>` file extracted from a combined mod `assets.xml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackedFile {
    /// Destination file name from the START marker.
    pub name: String,
    /// Complete `<ModOps>` XML for that file.
    pub xml: String,
}

/// Outcome of unpacking a mod into the workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnpackOutcome {
    /// Extracted XML file names.
    pub files: Vec<String>,
    /// Number of copied data files.
    pub data_files: usize,
}

/// Outcome of writing `modtool.tag`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModTagOutcome {
    /// Written tag file.
    pub path: PathBuf,
    /// `<Standard><GUID>` values written after `GUIDs used:`.
    pub guids: Vec<String>,
}

fn find_tag_end(text: &str, start: usize) -> Option<(usize, bool)> {
    let mut quote: Option<char> = None;
    for (offset, character) in text[start + 1..].char_indices() {
        match quote {
            Some(active) => {
                if character == active {
                    quote = None;
                }
            }
            None => match character {
                '"' | '\'' => quote = Some(character),
                '>' => {
                    let end = start + 1 + offset + 1;
                    let self_closing = text[start..end]
                        .trim_end_matches('>')
                        .trim_end()
                        .ends_with('/');
                    return Some((end, self_closing));
                }
                _ => {}
            },
        }
    }
    None
}

/// Inner XML of the root `<ModOps>` element, used by `PACKMOD` to flatten
/// each source file into the combined document.
fn root_inner_xml(document: &Document, path: &Path) -> Result<String, DocklandsError> {
    let root = modops_root(document, path)?;
    let name = document.name(root).unwrap_or("ModOps").to_owned();
    let text = document.to_string();
    let mut position = 0usize;
    loop {
        let Some(relative) = text[position..].find('<') else {
            return Err(DocklandsError::InvalidData {
                context: path.display().to_string(),
                message: "could not locate the <ModOps> start tag".to_owned(),
            });
        };
        let at = position + relative;
        let rest = &text[at..];
        if rest.starts_with("<?") {
            let Some(end) = text[at + 2..].find("?>") else {
                return Err(DocklandsError::InvalidData {
                    context: path.display().to_string(),
                    message: "unterminated processing instruction".to_owned(),
                });
            };
            position = at + 2 + end + 2;
            continue;
        }
        if rest.starts_with("<!--") {
            let Some(end) = text[at + 4..].find("-->") else {
                return Err(DocklandsError::InvalidData {
                    context: path.display().to_string(),
                    message: "unterminated comment".to_owned(),
                });
            };
            position = at + 4 + end + 3;
            continue;
        }
        if rest.starts_with("<!") || rest.starts_with("</") {
            let Some((end, _)) = find_tag_end(&text, at) else {
                return Err(DocklandsError::InvalidData {
                    context: path.display().to_string(),
                    message: "unterminated markup declaration".to_owned(),
                });
            };
            position = end;
            continue;
        }
        let tag_name_end = text[at + 1..]
            .find(|character: char| {
                character.is_whitespace() || character == '>' || character == '/'
            })
            .map(|offset| at + 1 + offset)
            .unwrap_or(text.len());
        let tag_name = &text[at + 1..tag_name_end];
        if tag_name != name {
            return Err(DocklandsError::InvalidData {
                context: path.display().to_string(),
                message: format!("first top-level element is <{tag_name}>, expected <{name}>"),
            });
        }
        let Some((start_end, self_closing)) = find_tag_end(&text, at) else {
            return Err(DocklandsError::InvalidData {
                context: path.display().to_string(),
                message: "unterminated <ModOps> start tag".to_owned(),
            });
        };
        if self_closing {
            return Ok(String::new());
        }
        let closing = format!("</{name}>");
        let Some(close_offset) = text[start_end..].rfind(&closing) else {
            return Err(DocklandsError::InvalidData {
                context: path.display().to_string(),
                message: format!("missing closing tag {closing}"),
            });
        };
        return Ok(text[start_end..start_end + close_offset].trim().to_string());
    }
}

fn packed_assets_xml(sources: &[(String, String)]) -> String {
    let mut combined = String::from("<?xml version=\"1.0\"?>\n<ModOps>\n");
    for (name, inner) in sources {
        combined.push_str(&format!("<!-- START {name} -->\n"));
        if !inner.is_empty() {
            combined.push_str(inner);
            combined.push('\n');
        }
        combined.push_str(&format!("<!-- END {name} -->\n"));
    }
    combined.push_str("</ModOps>\n");
    combined
}

/// `PACKMOD` (69462): pack the working folder into `package_dir`.
///
/// * Copies `<workspace>/data` to `<package_dir>/data`, skipping any stale
///   `data/config/export/main/asset/assets.xml` (the original copied it and
///   deleted it again before writing the combined file).
/// * Packs every top-level `*.xml` in deterministic file-name order between
///   `<!-- START name -->` / `<!-- END name -->` markers.
/// * Validates each source file and the combined output (the original did
///   neither).
pub fn pack_workspace(workspace: &Path, package_dir: &Path) -> Result<PackOutcome, DocklandsError> {
    let entries = list_files(workspace)?;
    let mut sources = Vec::new();
    for (name, path) in entries {
        if !extension_is_xml(&name) {
            continue;
        }
        let document = read_xml_file(&path)?;
        sources.push((name, root_inner_xml(&document, &path)?));
    }
    if sources.is_empty() {
        return Err(DocklandsError::EmptyPackage(workspace.to_path_buf()));
    }
    let combined = packed_assets_xml(&sources);
    let assets_path = package_dir.join(ASSETS_XML_RELATIVE_PATH);
    parse_xml_bytes(combined.as_bytes(), &assets_path).map_err(|error| {
        DocklandsError::InvalidPackageFile {
            name: "assets.xml".to_owned(),
            details: error.to_string(),
        }
    })?;
    fs::create_dir_all(package_dir).map_err(|error| io_error(package_dir, error))?;
    let data_source = workspace.join("data");
    let data_files = if data_source.is_dir() {
        copy_tree(&data_source, &package_dir.join("data"), &|relative| {
            relative.eq_ignore_ascii_case("config/export/main/asset/assets.xml")
        })?
    } else {
        0
    };
    write_bytes_atomic(&assets_path, combined.as_bytes())?;
    Ok(PackOutcome {
        files: sources.into_iter().map(|(name, _)| name).collect(),
        data_files,
        assets_path,
    })
}

/// `UNPACKMOD`'s split phase: split a combined mod
/// `assets.xml` into per-file `<ModOps>` documents.
///
/// Fixes: marker names are validated as plain `.xml` file names, duplicate or
/// nested/unterminated markers are errors, and every extracted document is
/// parsed and checked for a `<ModOps>` root before anything is returned.
pub fn split_packed_assets(xml: &str) -> Result<Vec<PackedFile>, DocklandsError> {
    let mut files: Vec<PackedFile> = Vec::new();
    let mut current: Option<(String, Vec<&str>)> = None;
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for line in xml.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("<!-- START ")
            && let Some(name) = rest.strip_suffix(" -->")
        {
            if let Some((open_name, _)) = &current {
                return Err(DocklandsError::InvalidData {
                    context: "combined assets.xml".to_owned(),
                    message: format!(
                        "START marker {name:?} appears before END marker for {open_name:?}"
                    ),
                });
            }
            let name = validate_plain_file_name(name, true)?;
            if !seen.insert(name.clone()) {
                return Err(DocklandsError::InvalidData {
                    context: "combined assets.xml".to_owned(),
                    message: format!("duplicate START marker for {name:?}"),
                });
            }
            current = Some((name, Vec::new()));
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("<!-- END ")
            && let Some(name) = rest.strip_suffix(" -->")
        {
            let name = name.trim();
            let Some((open_name, body)) = current.take() else {
                return Err(DocklandsError::InvalidData {
                    context: "combined assets.xml".to_owned(),
                    message: format!("END marker {name:?} without a START marker"),
                });
            };
            if open_name != name {
                return Err(DocklandsError::InvalidData {
                    context: "combined assets.xml".to_owned(),
                    message: format!(
                        "END marker {name:?} does not match open START marker {open_name:?}"
                    ),
                });
            }
            let body_text = body.join("\n");
            let body_trimmed = body_text.trim_matches('\n');
            let wrapped = if body_trimmed.is_empty() {
                "<?xml version=\"1.0\"?>\n<ModOps>\n</ModOps>\n".to_owned()
            } else {
                format!("<?xml version=\"1.0\"?>\n<ModOps>\n{body_trimmed}\n</ModOps>\n")
            };
            let probe = PathBuf::from(&open_name);
            let document = parse_xml_bytes(wrapped.as_bytes(), &probe).map_err(|error| {
                DocklandsError::InvalidPackageFile {
                    name: open_name.clone(),
                    details: error.to_string(),
                }
            })?;
            modops_root(&document, &probe).map_err(|error| DocklandsError::InvalidPackageFile {
                name: open_name.clone(),
                details: error.to_string(),
            })?;
            files.push(PackedFile {
                name: open_name,
                xml: wrapped,
            });
            continue;
        }
        if let Some((_, body)) = current.as_mut() {
            body.push(line);
        }
    }
    if let Some((open_name, _)) = current {
        return Err(DocklandsError::InvalidData {
            context: "combined assets.xml".to_owned(),
            message: format!("START marker for {open_name:?} has no matching END marker"),
        });
    }
    if files.is_empty() {
        return Err(DocklandsError::EmptyPackage(PathBuf::from(
            "<combined assets.xml>",
        )));
    }
    Ok(files)
}

/// `UNPACKMOD` (69493): replace `workspace` with the files of a mod. The mod must
/// contain the files `required`; a broken one leaves the workspace as it was.
pub fn unpack_mod_into(
    mod_dir: &Path,
    workspace: &Path,
    required: &[&str],
) -> Result<UnpackOutcome, DocklandsError> {
    let combined_path = mod_dir.join(ASSETS_XML_RELATIVE_PATH);
    let combined = read_xml_file(&combined_path)?;
    modops_root(&combined, &combined_path)?;
    let files = split_packed_assets(combined.source())?;
    if let Some(missing) = required.iter().find(|name| {
        !files
            .iter()
            .any(|file| file.name.eq_ignore_ascii_case(name))
    }) {
        return Err(DocklandsError::MissingFile(mod_dir.join(missing)));
    }
    let stage = unique_sibling(workspace, "stage");
    let build = || -> Result<usize, DocklandsError> {
        fs::create_dir_all(&stage).map_err(|error| io_error(&stage, error))?;
        let data = mod_dir.join("data");
        let data_files = if data.is_dir() {
            copy_tree(&data, &stage.join("data"), &|relative| {
                relative.eq_ignore_ascii_case("config/export/main/asset/assets.xml")
            })?
        } else {
            0
        };
        for file in &files {
            write_bytes_atomic(&stage.join(&file.name), file.xml.as_bytes())?;
        }
        swap_dir(&stage, workspace)?;
        Ok(data_files)
    };
    let data_files = build().inspect_err(|_| {
        let _ = remove_dir_if_exists(&stage);
    })?;
    Ok(UnpackOutcome {
        files: files.into_iter().map(|file| file.name).collect(),
        data_files,
    })
}

/// `CREATEMODTAG` (69447): write `modtool.tag` with the content type and
/// every `<Standard><GUID>` value of the combined `assets.xml`, in document
/// order.
pub fn write_modtool_tag(
    package_dir: &Path,
    mod_type: &str,
) -> Result<ModTagOutcome, DocklandsError> {
    let assets_path = package_dir.join(ASSETS_XML_RELATIVE_PATH);
    let document = read_xml_file(&assets_path)?;
    let root = modops_root(&document, &assets_path)?;
    let mut guids = Vec::new();
    for standard in document.descendants_named(root, "Standard") {
        if let Some(node) = document.child(standard, "GUID") {
            let text = document
                .text_content(node)
                .map(|text| text.trim().to_owned())
                .unwrap_or_default();
            if !text.is_empty() {
                guids.push(text);
            }
        }
    }
    let mut tag = format!("[ModTool]\r\n{mod_type}\r\n\r\nGUIDs used:\r\n");
    for guid in &guids {
        tag.push_str(guid);
        tag.push_str("\r\n");
    }
    let path = package_dir.join("modtool.tag");
    write_bytes_atomic(&path, tag.as_bytes())?;
    Ok(ModTagOutcome { path, guids })
}

/// The mod folders in `mods_root` whose names start with `prefix`
/// (`SEPMODLOAD` 58796), in the order of Windows.
pub fn list_mods(mods_root: &Path, prefix: &str) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(mods_root)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| {
            name.get(..prefix.len())
                .is_some_and(|start| start.eq_ignore_ascii_case(prefix))
        })
        .collect();
    crate::modmanager::sort_names(&mut names);
    names
}

/// Name of an exported mod (69222): `CLEANSTRING` and the prefix of its editor
/// (`dock_`, `res_`). `None` when nothing usable is left.
pub fn export_mod_name(raw: &str, prefix: &str) -> Option<String> {
    let name = clean_string(raw, CleanStringMode::Lower);
    if name.is_empty() || name.trim_matches('.').is_empty() {
        return None;
    }
    let name = if name.starts_with(prefix) {
        name
    } else {
        format!("{prefix}{name}")
    };
    validate_plain_file_name(&name, false).ok()
}

/// Write the workspace into the mod folder `target` (`PACKMOD` 69462 and
/// `CREATEMODTAG`). Other files of an older export stay, like in the original.
/// The old folder is only replaced when everything worked.
pub fn export_workspace(
    workspace: &Path,
    target: &Path,
    mod_type: &str,
) -> Result<(), DocklandsError> {
    let stage = unique_sibling(target, "stage");
    let build = || -> Result<(), DocklandsError> {
        if target.is_dir() {
            copy_tree(target, &stage, &|_| false)?;
        }
        pack_workspace(workspace, &stage)?;
        write_modtool_tag(&stage, mod_type)?;
        swap_dir(&stage, target)
    };
    build().inspect_err(|_| {
        let _ = remove_dir_if_exists(&stage);
    })
}

/// Move `stage` to `target`. A folder already there is kept until that worked.
fn swap_dir(stage: &Path, target: &Path) -> Result<(), DocklandsError> {
    let backup = unique_sibling(target, "old");
    let replaced = target.exists();
    if replaced {
        fs::rename(target, &backup).map_err(|error| io_error(target, error))?;
    }
    if let Err(error) = fs::rename(stage, target) {
        if replaced {
            let _ = fs::rename(&backup, target);
        }
        return Err(io_error(target, error));
    }
    if replaced {
        // The new folder is complete; a leftover copy does no harm.
        let _ = remove_dir_if_exists(&backup);
    }
    Ok(())
}
