//! "Which objects are written, and their file names."

use super::*;

/// C# selection condition (lines 690-695):
/// `foreach value in templates_used: if (!Template.Contains(value) &&
/// BaseAssetGUID.Length <= 0) continue; ... break;`. Because the loop has to
/// run at least once, an empty template list selects nothing even when
/// `BaseAssetGUID` is present.
pub(super) fn selects_asset(template: &str, base_guid: &str, templates: &[String]) -> bool {
    !templates.is_empty()
        && (!base_guid.is_empty()
            || templates
                .iter()
                .any(|value| template.contains(value.as_str())))
}

/// Port of `makeFileName` (lines 1009-1026): localized display name, 64-char
/// truncation, Windows `Path.GetInvalidFileNameChars()` -> `_`, and
/// `<GUID> [<name>].xml`. **Safety fix:** the GUID part is sanitized too
/// (C# concatenated it raw, allowing path traversal) and no separator can
/// survive into the result.
pub fn make_file_name(
    guid: &str,
    name: &str,
    translator: Option<&HashMap<String, String>>,
) -> String {
    let mut display_name = name.to_owned();
    if let Some(translated) = translator
        .and_then(|translator| translator.get(guid))
        .filter(|translated| !translated.is_empty())
    {
        display_name = translated.clone();
    }
    let truncated: String = display_name.chars().take(64).collect();
    let clean_name: String = truncated
        .chars()
        .map(|c| if is_invalid_filename_char(c) { '_' } else { c })
        .collect();
    let clean_guid: String = guid
        .chars()
        .map(|c| if is_invalid_filename_char(c) { '_' } else { c })
        .collect();
    format!("{clean_guid} [{clean_name}].xml")
}

/// Windows `Path.GetInvalidFileNameChars()` (the original is a Windows-only
/// .NET Framework program): C0 controls plus `" < > | : * ? \ /`.
fn is_invalid_filename_char(c: char) -> bool {
    c < '\u{20}' || matches!(c, '"' | '<' | '>' | '|' | ':' | '*' | '?' | '\\' | '/')
}

/// Port of the `-c` comment sanitizer in `formatXML` (lines 869-884).
///
/// Order matters and follows C# exactly:
/// 1. each invalid filename char -> `_`;
/// 2. characters outside U+0020..U+00FF are removed;
/// 3. `<`, `>`, `!` are removed (the first two were already `_` on Windows);
/// 4. hyphen runs are collapsed until no `--` remains (C# did one non-overlapping
///    pass, so `---` still contained `--` and `CreateComment` threw);
/// 5. wrap in spaces, truncate to 128 characters + `...` when longer.
pub fn sanitize_comment_text(raw: &str) -> String {
    let mut text: String = raw
        .chars()
        .map(|c| if is_invalid_filename_char(c) { '_' } else { c })
        .collect();
    text.retain(|c| (' '..='\u{ff}').contains(&c));
    text.retain(|c| !matches!(c, '<' | '>' | '!'));
    // Fixed C# defect: `Replace("--", "-")` once can leave `--` behind for a
    // run of three or more hyphens, which makes the comment illegal. Collapse
    // until none remain so the intended comment is still emitted.
    while text.contains("--") {
        text = text.replace("--", "-");
    }
    // After the range filter every character is one UTF-16 code unit, so the
    // C# `Length` checks are exact here.
    if text.chars().count() <= 128 {
        format!(" {text} ")
    } else {
        let prefix: String = text.chars().take(128).collect();
        format!(" {prefix}... ")
    }
}

/// Modtool sibling folders for a template, in C# save order (`xmlSaveToFolders`
/// lines 724-790). Paths use `/` and are relative to
/// [`ModToolTargets::sibling_root`]. Empty for ordinary templates.
pub fn modtool_folders_for_template(template: &str) -> Vec<&'static str> {
    if template == "RewardPool" {
        vec!["RewardPool"]
    } else if template == "ProductionChain" {
        vec!["ProductionChain"]
    } else if template == "RewardItemPool" {
        vec!["RewardItemPool"]
    } else if template == "ItemEffectTargetPool" {
        // C# folder name is `_lEffects`, not the template name.
        vec!["_lEffects"]
    } else if template == "PopulationLevel7" {
        vec!["PopulationLevel7", "PopulationLevel7/org"]
    } else if template.contains("ResidenceBuilding") {
        vec!["_lResidents", "_lResidents/org"]
    } else if template == "Region" {
        vec!["_lRegion", "_lRegion/org"]
    } else if template == "Trigger" {
        vec!["Trigger"]
    } else if template == "FeatureUnlock" {
        vec!["FeatureUnlock"]
    } else {
        Vec::new()
    }
}
