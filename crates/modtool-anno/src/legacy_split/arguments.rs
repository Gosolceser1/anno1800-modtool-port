//! "Command line and the choice of the source files."

use super::*;

/// Parse the legacy command line. The first three arguments are always
/// `source`, `out`, `lang` (C# indexes `args[0..2]` literally); flags are
/// matched against every argument with `args.Contains` semantics, exactly like
/// C#, so the documented trailing positions and all AutoIt call sites work.
/// Unknown flags are ignored.
///
/// `-h` (alone) and fewer than three arguments return
/// [`LegacySplitError::Help`], mirroring C#'s help-and-exit-1 paths.
pub fn parse_legacy_args(args: &[String]) -> Result<LegacyArgs, LegacySplitError> {
    if args.len() == 1 && args[0] == "-h" {
        return Err(LegacySplitError::Help(LEGACY_USAGE));
    }
    if args.len() < 3 {
        return Err(LegacySplitError::Help(LEGACY_USAGE));
    }
    let flags = args;
    let has = |flag: &str| flags.iter().any(|arg| arg == flag);
    // C# uses `First(param => param.Contains("-g:"))` and removes the first
    // three characters. Only the documented `-g:VALUE` spelling is accepted
    // here; the same applies to `-u:FILE`.
    let guid_only = flags
        .iter()
        .find_map(|arg| arg.strip_prefix("-g:"))
        .filter(|value| !value.is_empty())
        .map(str::to_owned);
    let modtool = has("-m");
    // C# Main lines 253-269 forced `-m` to `..\res\used_templates.txt` and
    // silently ignored `-u:file`. Fixed: an explicit custom list is honored in
    // both modes; the default is the bundled resource (same file as modtool's
    // `..\res\used_templates.txt`).
    let templates = match flags.iter().find_map(|arg| arg.strip_prefix("-u:")) {
        Some(path) => TemplateList::File(PathBuf::from(path)),
        None => TemplateList::Bundled,
    };
    Ok(LegacyArgs {
        source_root: PathBuf::from(&args[0]),
        out_dir: PathBuf::from(&args[1]),
        language: Language::from_legacy(&args[2]),
        comments: has("-c"),
        fix: has("-f"),
        template_folders: has("-t"),
        overwrite: has("-y"),
        templates,
        guid_only,
        modtool,
    })
}

/// Lines of the bundled `used_templates.txt` (default list).
pub fn bundled_used_templates() -> Vec<String> {
    split_csharp_lines(BUNDLED_USED_TEMPLATES)
}

/// `File.ReadAllLines` semantics: strips a UTF-8 BOM, splits on CRLF, LF or
/// lone CR, and does not add an empty line for a trailing newline.
pub(super) fn split_csharp_lines(text: &str) -> Vec<String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines = Vec::new();
    let mut current = String::new();
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '\r' => {
                if characters.peek() == Some(&'\n') {
                    characters.next();
                }
                lines.push(std::mem::take(&mut current));
            }
            '\n' => lines.push(std::mem::take(&mut current)),
            other => current.push(other),
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

/// The 131-entry `templates_used` fallback array.
pub fn builtin_used_templates() -> Vec<String> {
    TEMPLATES_USED.iter().map(|s| (*s).to_owned()).collect()
}

/// Inspect a legacy `<source>` folder. Mirrors the C# distinction between a
/// local folder (`src_folder = <source>\`) and a game folder that needed RDA
/// extraction (`src_folder = .\`), but reports the missing local files instead
/// of extracting.
pub fn plan_local_source(root: &Path, language: &Language) -> SourcePlan {
    let source = LocalSource::from_folder(root, language);
    if !root.is_dir() {
        return SourcePlan::Ready(source);
    }
    let mut missing = Vec::new();
    if !source.assets.is_file() {
        missing.push("assets.xml".to_owned());
    }
    if !source.templates.is_file() {
        missing.push("templates.xml".to_owned());
    }
    if !source.properties.is_file() {
        missing.push("properties.xml".to_owned());
    }
    if let Some(texts) = &source.texts
        && !texts.is_file()
    {
        missing.push(
            texts
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| texts.display().to_string()),
        );
    }
    if missing.is_empty() {
        SourcePlan::Ready(source)
    } else {
        SourcePlan::NeedsRdaExtract {
            root: root.to_path_buf(),
            missing,
            filter: RDA_EXTRACT_FILTER,
        }
    }
}
