use super::*;

// ---------------------------------------------------------------------------
// Local help: anchors, fallback, targets, toolbar and window state
// ---------------------------------------------------------------------------

fn write_help(app: &Path, directory: &str) {
    write_file(
        &app.join("html").join(directory).join("modtool.htm"),
        "<html><body><a name=\"welcome\"></a></body></html>",
    );
}

/// Collect `name="..."` / `name=...` tokens from the shipped help HTML
/// (case-insensitive, matching the anchors used by the AutoIt INFOBOX calls).
fn html_anchor_names(html: &str) -> HashSet<String> {
    let lower = html.to_ascii_lowercase();
    let mut names = HashSet::new();
    let mut rest = lower.as_str();
    while let Some(position) = rest.find("name=") {
        rest = &rest[position + 5..];
        let stripped = rest.trim_start();
        if let Some(quoted) = stripped.strip_prefix('"')
            && let Some(end) = quoted.find('"')
        {
            names.insert(quoted[..end].to_owned());
            rest = &quoted[end + 1..];
            continue;
        }
        let end = stripped
            .find(|character: char| character.is_whitespace() || character == '>')
            .unwrap_or(0);
        if end > 0 {
            names.insert(stripped[..end].to_owned());
            rest = &stripped[end..];
        } else {
            rest = stripped;
        }
    }
    names
}

#[test]
fn help_anchors_round_trip_and_exist_in_the_shipped_help_html() {
    assert_eq!(HelpAnchor::ALL.len(), 34);
    assert_eq!(HelpAnchor::Settings.as_str(), "settings");
    assert_eq!(HelpAnchor::Region.as_str(), "Region");
    assert_eq!(HelpAnchor::AddGoods.as_str(), "addGoods");
    assert_eq!(HelpAnchor::StartOptions.as_str(), "startoptions");
    assert_eq!(HelpAnchor::Settings.to_string(), "#settings");
    assert_eq!(
        HelpAnchor::from_tag("#settings"),
        Some(HelpAnchor::Settings)
    );
    assert_eq!(HelpAnchor::from_tag("settings"), Some(HelpAnchor::Settings));
    assert_eq!(HelpAnchor::from_tag("#ReGiOn"), Some(HelpAnchor::Region));
    assert_eq!(HelpAnchor::from_tag("addGoods"), Some(HelpAnchor::AddGoods));
    assert_eq!(
        HelpAnchor::from_tag("  #WELCOME "),
        Some(HelpAnchor::Welcome)
    );
    assert_eq!(HelpAnchor::from_tag("#nope"), None);
    assert_eq!(HelpAnchor::from_tag(""), None);
    assert_eq!(ABOUT_HELP_ANCHOR, HelpAnchor::Settings);
    assert_eq!(GLOBAL_HELP_ANCHOR, HelpAnchor::StartOptions);
    assert_eq!(
        ABOUT_HELP_ANCHOR.as_str(),
        "settings",
        "65662 INFOBOX(\"#settings\")"
    );
    let unique: HashSet<&str> = HelpAnchor::ALL
        .iter()
        .map(|anchor| anchor.as_str())
        .collect();
    assert_eq!(unique.len(), HelpAnchor::ALL.len());

    // The shipped HTML must contain every anchor this backend can emit. This
    // is the only evidence that our constants match the real help file.
    let Some(modtool) = distribution_modtool_dir() else {
        eprintln!("distribution ModTool folder not present; skipping HTML anchor check");
        return;
    };
    let html_path = modtool.join("html").join("Ger").join("modtool.htm");
    if !html_path.is_file() {
        eprintln!("shipped help HTML not present; skipping anchor check");
        return;
    }
    let html = decode_text(&fs::read(&html_path).expect("read shipped help HTML")).0;
    let names = html_anchor_names(&html);
    for anchor in HelpAnchor::ALL {
        if anchor == HelpAnchor::TargetList {
            // Known legacy gap: INFOBOX("#targetlist") (73020) points at a
            // bookmark that does not exist in the shipped German help file
            // (IE simply showed the top of the page). The tag is kept so a
            // corrected help file can define it.
            continue;
        }
        let name = anchor.as_str().to_ascii_lowercase();
        assert!(
            names.contains(&name),
            "help anchor {anchor} (#{}) is missing from shipped html/Ger/modtool.htm",
            anchor.as_str()
        );
    }
    assert!(
        !names.contains("targetlist"),
        "if a future help file defines targetlist, remove the legacy-gap exemption"
    );
    // The original created $BTHELPGLOBAL but never wired it; the HTML has a
    // start-options bookmark, which GLOBAL_HELP_ANCHOR now uses.
    assert!(names.contains("startoptions"));
    assert!(!modtool.join("AssetEditor.ini").exists());
    let load = Settings::load(&modtool).expect("load shipped (config-less) distribution");
    assert!(
        !load.report.existed,
        "the shipped distribution has no AssetEditor.ini"
    );
    assert_eq!(load.settings, Settings::default());
}

#[test]
fn help_file_resolution_falls_back_to_german_and_targets_file_urls() {
    let temp = scratch();
    let app = temp.path().join("app");
    write_help(&app, "Ger");

    let german = resolve_help_file(&app, Language::German);
    assert!(german.exists);
    assert!(!german.fallback_to_german);
    assert_eq!(german.path.file_name().unwrap(), "modtool.htm");
    assert_eq!(german.path.parent().unwrap().file_name().unwrap(), "Ger");

    // English is missing: INFOBOX resolves the German page (68270–68272).
    let english = resolve_help_file(&app, Language::English);
    assert!(english.exists);
    assert!(english.fallback_to_german);
    assert_eq!(english.path.parent().unwrap().file_name().unwrap(), "Ger");

    write_help(&app, "Eng");
    let english = resolve_help_file(&app, Language::English);
    assert!(english.exists);
    assert!(!english.fallback_to_german);
    assert_eq!(english.path.parent().unwrap().file_name().unwrap(), "Eng");

    // Missing page in both languages: return a path with exists=false.
    let missing_app = temp.path().join("no-help");
    let missing = resolve_help_file(&missing_app, Language::French);
    assert!(!missing.exists);
    assert!(!missing.fallback_to_german);
    assert_eq!(
        missing.path,
        missing_app.join("html").join("fra").join("modtool.htm")
    );

    // INFOBOX/SHOWFIRSTRUN target: current language, German fallback,
    // fragment and file URL.
    let target = help_target(&app, Language::English, HelpAnchor::Settings);
    assert_eq!(target.anchor, Some(HelpAnchor::Settings));
    assert_eq!(target.tag, "settings");
    assert_eq!(target.fragment().as_deref(), Some("#settings"));
    assert_eq!(target.file.parent().unwrap().file_name().unwrap(), "Eng");
    assert!(target.uri.starts_with("file:///"));
    assert!(
        target.uri.ends_with("/html/Eng/modtool.htm#settings"),
        "{}",
        target.uri
    );

    // file_url escapes spaces and '#' and uses forward slashes.
    assert_eq!(
        file_url(Path::new(r"C:\My Tools\Anno #1\modtool.htm")),
        "file:///C:/My%20Tools/Anno%20%231/modtool.htm"
    );
    assert_eq!(file_url(Path::new("/tmp/a b.htm")), "file:///tmp/a%20b.htm");
}
