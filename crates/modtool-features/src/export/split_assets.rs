//! The asset splitter (`EXPORTTEMPLATES` 68539, `SPLITASSETS` 68691).

use modtool_core::xml::read_xml_document;

use super::*;

/// Options for [`export_templates`] (`EXPORTTEMPLATES`, 68539–68570).
#[derive(Debug, Clone)]
pub struct ExportTemplatesOptions<'a> {
    /// `$GGTEMPLATES`: normally `source_xml/templates.xml`.
    pub templates_xml: PathBuf,
    /// Folder selected in the splitter GUI; the templates are written to
    /// `<target_dir>/Templates`.
    pub target_dir: PathBuf,
    /// `$ODICTIONARY` used for `TEXTFORID` comments; no comments when `None`.
    pub dictionary: Option<&'a GameTextDictionary>,
}

impl<'a> ExportTemplatesOptions<'a> {
    /// Default paths used by `CREATESPLITASSETSGUI`:
    /// `<app_dir>/source_xml/templates.xml` → `<target_dir>/Templates`.
    pub fn new(app_dir: &Path, target_dir: &Path) -> Self {
        Self {
            templates_xml: app_dir.join("source_xml").join("templates.xml"),
            target_dir: target_dir.to_path_buf(),
            dictionary: None,
        }
    }
}

/// Result of [`export_templates`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExportTemplatesReport {
    /// `<target_dir>/Templates`.
    pub templates_dir: PathBuf,
    /// Number of template files written.
    pub templates_written: usize,
    /// Number of localized `<!-- ... -->` comments inserted.
    pub comments_inserted: usize,
    /// Written files, sorted.
    pub files: Vec<PathBuf>,
    /// Non-fatal conditions (unclosed blocks, duplicate/unsafe names, ...).
    pub warnings: Vec<String>,
}

/// `GETXMLVAL` (47416): the text between the first `>` and the next `<`.
pub(super) fn line_element_text(line: &str) -> &str {
    let Some(open) = line.find('>') else {
        return "";
    };
    let rest = &line[open + 1..];
    match rest.find('<') {
        Some(close) => &rest[..close],
        None => "",
    }
}

pub(super) fn tag_text(line: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = line.find(&open)? + open.len();
    let end = line[start..].find(&close)? + start;
    Some(line[start..end].trim().to_owned())
}

pub(super) fn is_template_open(line: &str) -> bool {
    // `XMLISTAGOPEN($LINE, "Template")` (47425–47430): the line must contain
    // `<Template>` and must not also contain `</Template>`.  This is what keeps
    // the inline `<Template>CharacterNotification</Template>` references inside
    // `<Properties>` from being mistaken for template blocks.
    line.contains("<Template>") && !line.contains("</Template>")
}

pub(super) fn is_template_close(line: &str) -> bool {
    // `XMLISTAGCLOSE($LINE, "Template")` (47431–47436).
    line.contains("</Template>") && !line.contains("<Template>")
}

/// `EXPORTTEMPLATES($TARGETDIR)` (68539–68570).
///
/// Reads `templates.xml`, and for every `<Template>` block writes
/// `<target_dir>/Templates/<Name>.xml` containing the block's raw lines (with
/// ` />` collapsed to `/>`); when a line's text is a known dictionary ID, the
/// localized text is inserted after it as `  <!-- … -->`.  Returns a report
/// instead of the original `1`/`0` and an error instead of silently doing
/// nothing when the source file is missing.
///
/// Fixes: an unclosed block is closed with a warning instead of indexing past
/// the source array; `<Name>` is looked up in the block (the original required
/// it on the line immediately after `<Template>`); unsafe/empty names are
/// sanitized or skipped; duplicate names keep the last block (the original
/// overwrote the earlier file); comment text is made XML-safe; no path can
/// escape the `Templates` folder.
pub fn export_templates(
    options: &ExportTemplatesOptions<'_>,
) -> Result<ExportTemplatesReport, ExportError> {
    let document = read_xml_document(&options.templates_xml)?;
    let source = document.source().to_owned();
    let lines: Vec<&str> = source.lines().collect();
    let templates_dir = options.target_dir.join("Templates");
    fs::create_dir_all(&templates_dir).map_err(|source| io_error(&templates_dir, source))?;

    let mut blocks: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut comments_inserted = 0usize;
    let mut index = 0usize;
    while index < lines.len() {
        if !is_template_open(lines[index]) {
            index += 1;
            continue;
        }
        let start = index;
        let mut depth: i32 = 0;
        let end;
        loop {
            let line = lines[index];
            if is_template_open(line) {
                depth += 1;
            }
            if is_template_close(line) {
                depth -= 1;
            }
            if depth <= 0 {
                end = index;
                break;
            }
            index += 1;
            if index >= lines.len() {
                warnings.push(format!(
                    "unclosed <Template> block starting at line {}; wrote the remaining {} line(s)",
                    start + 1,
                    lines.len() - start
                ));
                end = lines.len() - 1;
                break;
            }
        }
        let block = &lines[start..=end];
        let name = block
            .get(1)
            .and_then(|line| tag_text(line, "Name"))
            .filter(|name| !name.is_empty())
            .or_else(|| block.iter().find_map(|line| tag_text(line, "Name")))
            .unwrap_or_default();
        if name.is_empty() {
            warnings.push(format!(
                "skipped <Template> block at line {} with no <Name>",
                start + 1
            ));
            index = end + 1;
            continue;
        }
        let safe_name = safe_file_name(&name, "template");
        if safe_name != name {
            warnings.push(format!(
                "template name {name:?} sanitized to {safe_name:?} for the output file name"
            ));
        }
        let mut output_lines: Vec<String> = Vec::with_capacity(block.len());
        for raw_line in block {
            let line = raw_line.replace(" />", "/>");
            output_lines.push(line.clone());
            if let Some(dictionary) = options.dictionary {
                let raw_text = line_element_text(&line);
                if !raw_text.is_empty() {
                    let localized = dictionary.text_for_id(raw_text);
                    if localized != raw_text {
                        output_lines.push(format!("  <!-- {} -->", comment_text(&localized)));
                        comments_inserted += 1;
                    }
                }
            }
        }
        if blocks.contains_key(&safe_name) {
            warnings.push(format!(
                "duplicate template name {safe_name:?}; the last block wins"
            ));
        }
        blocks.insert(safe_name, output_lines);
        index = end + 1;
    }

    let mut files = Vec::with_capacity(blocks.len());
    for (name, output_lines) in &blocks {
        let mut content = output_lines.join("\r\n");
        content.push_str("\r\n");
        let path = templates_dir.join(format!("{name}.xml"));
        write_atomic(&path, content.as_bytes())?;
        files.push(path);
    }
    files.sort();
    Ok(ExportTemplatesReport {
        templates_dir,
        templates_written: files.len(),
        comments_inserted,
        files,
        warnings,
    })
}

// ---------------------------------------------------------------------------
// SPLITASSETS / CREATESPLITASSETSGUI data workflow
// ---------------------------------------------------------------------------

/// The template filter list used by [`split_assets`].
#[derive(Debug, Clone, Default)]
pub enum SplitTemplateList {
    /// The fixed GUI workflow: use `bin/assetsplit.txt` when it exists (the list
    /// edited by "Edit…" and restored by "Standard"), otherwise
    /// `bin/used_templates.txt`, otherwise the bundled list.
    #[default]
    Default,
    /// Explicit list file.
    File(PathBuf),
    /// Bundled `res/used_templates.txt` (what the old C# read as `used_templates.txt`).
    Bundled,
    /// The 131-entry built-in list compiled into AssetSplit.
    Builtin,
}

/// Options for [`split_assets`] (`SPLITASSETS`, 68691–68743).
#[derive(Debug, Clone)]
pub struct SplitAssetsOptions {
    /// `@ScriptDir`; used to resolve `bin/assetsplit.txt` and
    /// `bin/used_templates.txt` for [`SplitTemplateList::Default`].
    pub app_dir: PathBuf,
    /// User-selected target folder; the output is written to
    /// `<target_dir>/Assets`.
    pub target_dir: PathBuf,
    /// The four local XML inputs (the old program read a `source_xml` folder
    /// prepared by RDA extraction / `CreateCache`).
    pub source: LocalSource,
    /// `-t`: move formatted assets into `<Template>/` subfolders.
    pub subfolders: bool,
    /// `-f`: complete assets with their base dependencies.
    pub fixes: bool,
    /// `-c`: insert translated GUID comments.
    pub comments: bool,
    /// Template filter list.
    pub template_list: SplitTemplateList,
    /// Delete a non-empty `<target_dir>/Assets` before writing (`DirRemove`,
    /// 68709).  Default `true`: what the Asset Splitter wrote before is written anew.
    pub replace_output: bool,
    /// Whether that also holds for a folder that the Asset Splitter did not write
    /// ([`foreign_output`]).  Default `false`: the original deletes such a folder with
    /// everything in it, unasked, and the target it offers is the desktop.  Set it after the
    /// user has said so.
    pub replace_foreign: bool,
}

impl SplitAssetsOptions {
    /// Options with the GUI defaults: subfolders, fixes and comments enabled,
    /// `bin/assetsplit.txt` filter and output replacement.
    pub fn new(
        app_dir: impl Into<PathBuf>,
        target_dir: impl Into<PathBuf>,
        source: LocalSource,
    ) -> Self {
        Self {
            app_dir: app_dir.into(),
            target_dir: target_dir.into(),
            source,
            subfolders: true,
            fixes: true,
            comments: true,
            template_list: SplitTemplateList::Default,
            replace_output: true,
            replace_foreign: false,
        }
    }
}

/// The file in `<target>/Assets` that says the Asset Splitter wrote the folder.  Such a folder
/// is written anew without a question.
pub const SPLIT_MARK_FILE: &str = "_AssetSplitter.txt";
const SPLIT_MARK_TEXT: &str =
    "The Asset Splitter of ModTool wrote this folder and writes it anew the next time.\r\n";

/// `<target_dir>/Assets`, if it holds something and the Asset Splitter did not write it: a
/// folder that [`split_assets`] does not replace unless the user has said so.
pub fn foreign_output(target_dir: &Path) -> Option<PathBuf> {
    let assets_dir = target_dir.join("Assets");
    let holds_something = fs::read_dir(&assets_dir).ok()?.next().is_some();
    (holds_something && !assets_dir.join(SPLIT_MARK_FILE).is_file()).then_some(assets_dir)
}

/// Result of [`split_assets`].
#[derive(Debug, Clone, Serialize)]
pub struct SplitAssetsReport {
    /// `<target_dir>/Assets`.
    pub assets_dir: PathBuf,
    /// Detailed summary from the `AssetSplit.exe` port.
    pub summary: LegacySplitSummary,
    /// Template list file used, when one was read from disk.
    pub template_list_file: Option<PathBuf>,
    /// Number of template entries in the resolved list.
    pub template_count: usize,
    /// `true` when `<assets_dir>/BaseAssetGUID` no longer exists after the run
    /// (`DirRemove($TARGETDIR & "\BaseAssetGUID")`, 68741).
    pub base_asset_folder_removed: bool,
    /// Non-fatal conditions raised by this wrapper (base folder removal, ...).
    pub warnings: Vec<String>,
}

/// `bin/assetsplit.txt` — the template filter file edited by the splitter GUI.
pub fn split_template_filter_path(app_dir: &Path) -> PathBuf {
    app_dir.join("bin").join("assetsplit.txt")
}

/// "Standard" button of `CREATESPLITASSETSGUI` (68649–68654):
/// `FileCopy(bin\assetsplit.backup, bin\assetsplit.txt, 1)`.
///
/// The shipped file is named `assetsplit.Backup`; the lookup accepts the
/// common spellings so the restore also works on case-sensitive file systems.
/// Missing backup is a structured error (the GUI showed "Error restoring
/// backup.").
pub fn restore_standard_template_filter(app_dir: &Path) -> Result<PathBuf, ExportError> {
    let bin = app_dir.join("bin");
    let candidates = [
        "assetsplit.backup",
        "assetsplit.Backup",
        "AssetSplit.Backup",
        "AssetSplit.backup",
    ];
    let backup = candidates
        .iter()
        .map(|name| bin.join(name))
        .find(|path| path.is_file())
        .ok_or_else(|| ExportError::MissingInput(bin.join("assetsplit.backup")))?;
    let destination = split_template_filter_path(app_dir);
    let bytes = read_bytes(&backup)?;
    write_atomic(&destination, &bytes)?;
    Ok(destination)
}

/// `SPLITASSETS($TARGETDIR, $SUBFOLDERS = 1, $FIXES = 1, $COMMENTS = 1)`
/// (68691–68743), backed by the Rust `AssetSplit.exe` port
/// (`modtool_anno::legacy_split`).
///
/// The output goes to `<target_dir>/Assets`; what an earlier run wrote there is
/// replaced (the original `DirRemove($TARGETDIR, 1)`, which deletes whatever is
/// there); after the run the `BaseAssetGUID` folder is deleted.  Template selection uses the splitter
/// GUI's `bin/assetsplit.txt` by default — see [`SplitTemplateList::Default`]
/// and deviation 6 in the module docs.  No external process is started, so the
/// `bin/fixer.txt` progress handshake and the progress bar are GUI-only.
pub fn split_assets(options: &SplitAssetsOptions) -> Result<SplitAssetsReport, ExportError> {
    let assets_dir = options.target_dir.join("Assets");
    if options.target_dir.is_file() {
        return Err(ExportError::InvalidInput(format!(
            "target folder is a file: {}",
            options.target_dir.display()
        )));
    }
    if options.replace_output
        && !options.replace_foreign
        && let Some(folder) = foreign_output(&options.target_dir)
    {
        return Err(ExportError::ForeignFolder(folder));
    }
    let (templates, template_list_file) = match &options.template_list {
        SplitTemplateList::Default => {
            let gui = split_template_filter_path(&options.app_dir);
            let used = options.app_dir.join("bin").join("used_templates.txt");
            if gui.is_file() {
                (TemplateList::File(gui.clone()), Some(gui))
            } else if used.is_file() {
                (TemplateList::File(used.clone()), Some(used))
            } else {
                (TemplateList::Bundled, None)
            }
        }
        SplitTemplateList::File(path) => (TemplateList::File(path.clone()), Some(path.clone())),
        SplitTemplateList::Bundled => (TemplateList::Bundled, None),
        SplitTemplateList::Builtin => (TemplateList::Builtin, None),
    };
    let template_count = templates.load()?.len();
    let legacy_options = LegacySplitOptions {
        source: options.source.clone(),
        out_dir: assets_dir.clone(),
        templates,
        comments: options.comments,
        fix: options.fixes,
        template_folders: options.subfolders,
        overwrite: if options.replace_output {
            SplitOverwritePolicy::ReplaceOutputRoot
        } else {
            SplitOverwritePolicy::FailIfNotEmpty
        },
        guid_only: None,
        modtool: None,
    };
    let summary = legacy_split::run_legacy_split(&legacy_options)?;
    // Only now: a run that failed may not have touched what was there.
    let mark = assets_dir.join(SPLIT_MARK_FILE);
    fs::write(&mark, SPLIT_MARK_TEXT).map_err(|source| io_error(&mark, source))?;

    let warnings = Vec::new();
    // 68741: `DirRemove` without the flag for its content, so a folder that
    // holds something stays.
    let base_folder = assets_dir.join(legacy_split::BASE_ASSET_FOLDER);
    let _ = fs::remove_dir(&base_folder);
    Ok(SplitAssetsReport {
        base_asset_folder_removed: !base_folder.exists(),
        assets_dir,
        summary,
        template_list_file,
        template_count,
        warnings,
    })
}
