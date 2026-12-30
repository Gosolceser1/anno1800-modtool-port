//! The pages and chapters of the local help.
//!
//! # Mistakes of the original that are corrected
//!
//! * **Help**: `BTHELPGLOBAL` (65059) was created but never handled; the
//!   port exposes [`GLOBAL_HELP_ANCHOR`] (`#startoptions`, which exists in
//!   the shipped help HTML) for it. `SHOWFIRSTRUN` used the current
//!   language's HTML without the German fallback that `INFOBOX` used;
//!   both now resolve through [`resolve_help_file`]. The shipped
//!   `html/Ger` directory is found even on case-sensitive filesystems.

use super::*;

/// Help bookmarks used by `INFOBOX` (`#settings`, `#buildmenu`, ...),
/// `SHOWFIRSTRUN` (`#welcome`) and the help toolbar (`#title`, `#content`).
///
/// The values are the literal `name="..."` anchors of the shipped
/// `html/Ger/modtool.htm`. `#startoptions` exists in the HTML but the
/// original never wired `$BTHELPGLOBAL` to it; it is exposed here as
/// [`GLOBAL_HELP_ANCHOR`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum HelpAnchor {
    /// `#welcome` — `SHOWFIRSTRUN` (55005).
    Welcome,
    /// `#settings` — `CREATEABOUTGUI` help button (65662).
    Settings,
    /// `#startoptions` — help for `CREATEGLOBALGUI` (button created at
    /// 65059 but never handled; fixed here).
    StartOptions,
    /// `#content` — `$IDBUTTON_CONTENT` (68282).
    Content,
    /// `#title` — `$IDBUTTON_HOME` (68286).
    Title,
    /// `#trigger` — trigger help (52259).
    Trigger,
    /// `#savemod` — save dialog help (53217).
    SaveMod,
    /// `#ignorelist` — ignore list help (58419).
    IgnoreList,
    /// `#fertilities` — fertility help (58777).
    Fertilities,
    /// `#modcomposer` — mod composer help (63972).
    ModComposer,
    /// `#emergency_trigger` — emergency trigger help (64445).
    EmergencyTrigger,
    /// `#modmanager` — mod manager help (64689).
    ModManager,
    /// `#fixguids` — duplicate GUID fixer help (67131).
    FixGuids,
    /// `#buildmenu` — build menu help (67643).
    BuildMenu,
    /// `#guidmanager` — GUID manager help (67932).
    GuidManager,
    /// `#splitter` — asset splitter help (68663).
    Splitter,
    /// `#docklands` — docklands help (69152, 68326).
    Docklands,
    /// `#research` — research help (70169, 68330).
    Research,
    /// `#demands` — demand help (71672).
    Demands,
    /// `#producteditor` — product help (71703, 68302).
    ProductEditor,
    /// `#targets` — target help (71894, 72441, 74120).
    Targets,
    /// `#farmeditor` — farm help (71898, 68306).
    FarmEditor,
    /// `#Region` — region help (71907, 72447; capital R in the HTML).
    Region,
    /// `#factoryeditor` — factory help (72443, 68310).
    FactoryEditor,
    /// `#changeinput` — input help (72912).
    ChangeInput,
    /// `#originlist` — origin list help (73016).
    OriginList,
    /// `#targetlist` — target list help (73020).
    ///
    /// The shipped `html/Ger/modtool.htm` contains no bookmark with this
    /// name (the original IE viewer silently showed the top of the page).
    /// The tag is kept so the ported help action stays identical and a
    /// corrected help file can provide the bookmark.
    TargetList,
    /// `#itemeditor` — item help (73020, 68314).
    ItemEditor,
    /// `#addGoods` — add-goods help (73029; camel case in the HTML).
    AddGoods,
    /// `#harbouractivity` — harbour activity help (73031).
    HarbourActivity,
    /// `#booster` — booster help (73033).
    Booster,
    /// `#shipeditor` — ship help (73695, 68318).
    ShipEditor,
    /// `#publiceditor` — public help (74220, 68322).
    PublicEditor,
    /// `#trelawney` — Trelawney help (77213).
    Trelawney,
}

impl HelpAnchor {
    /// Every anchor in declaration order.
    pub const ALL: [HelpAnchor; 34] = [
        HelpAnchor::Welcome,
        HelpAnchor::Settings,
        HelpAnchor::StartOptions,
        HelpAnchor::Content,
        HelpAnchor::Title,
        HelpAnchor::Trigger,
        HelpAnchor::SaveMod,
        HelpAnchor::IgnoreList,
        HelpAnchor::Fertilities,
        HelpAnchor::ModComposer,
        HelpAnchor::EmergencyTrigger,
        HelpAnchor::ModManager,
        HelpAnchor::FixGuids,
        HelpAnchor::BuildMenu,
        HelpAnchor::GuidManager,
        HelpAnchor::Splitter,
        HelpAnchor::Docklands,
        HelpAnchor::Research,
        HelpAnchor::Demands,
        HelpAnchor::ProductEditor,
        HelpAnchor::Targets,
        HelpAnchor::FarmEditor,
        HelpAnchor::Region,
        HelpAnchor::FactoryEditor,
        HelpAnchor::ChangeInput,
        HelpAnchor::OriginList,
        HelpAnchor::TargetList,
        HelpAnchor::ItemEditor,
        HelpAnchor::AddGoods,
        HelpAnchor::HarbourActivity,
        HelpAnchor::Booster,
        HelpAnchor::ShipEditor,
        HelpAnchor::PublicEditor,
        HelpAnchor::Trelawney,
    ];

    /// The fragment without the leading `#`, exactly as written in the HTML.
    pub const fn as_str(self) -> &'static str {
        match self {
            HelpAnchor::Welcome => "welcome",
            HelpAnchor::Settings => "settings",
            HelpAnchor::StartOptions => "startoptions",
            HelpAnchor::Content => "content",
            HelpAnchor::Title => "title",
            HelpAnchor::Trigger => "trigger",
            HelpAnchor::SaveMod => "savemod",
            HelpAnchor::IgnoreList => "ignorelist",
            HelpAnchor::Fertilities => "fertilities",
            HelpAnchor::ModComposer => "modcomposer",
            HelpAnchor::EmergencyTrigger => "emergency_trigger",
            HelpAnchor::ModManager => "modmanager",
            HelpAnchor::FixGuids => "fixguids",
            HelpAnchor::BuildMenu => "buildmenu",
            HelpAnchor::GuidManager => "guidmanager",
            HelpAnchor::Splitter => "splitter",
            HelpAnchor::Docklands => "docklands",
            HelpAnchor::Research => "research",
            HelpAnchor::Demands => "demands",
            HelpAnchor::ProductEditor => "producteditor",
            HelpAnchor::Targets => "targets",
            HelpAnchor::FarmEditor => "farmeditor",
            HelpAnchor::Region => "Region",
            HelpAnchor::FactoryEditor => "factoryeditor",
            HelpAnchor::ChangeInput => "changeinput",
            HelpAnchor::OriginList => "originlist",
            HelpAnchor::TargetList => "targetlist",
            HelpAnchor::ItemEditor => "itemeditor",
            HelpAnchor::AddGoods => "addGoods",
            HelpAnchor::HarbourActivity => "harbouractivity",
            HelpAnchor::Booster => "booster",
            HelpAnchor::ShipEditor => "shipeditor",
            HelpAnchor::PublicEditor => "publiceditor",
            HelpAnchor::Trelawney => "trelawney",
        }
    }

    /// Parse `tag` with or without a leading `#`, case-insensitively, and
    /// return the canonical anchor.
    pub fn from_tag(tag: &str) -> Option<HelpAnchor> {
        let trimmed = tag.trim();
        let name = trimmed.strip_prefix('#').unwrap_or(trimmed);
        HelpAnchor::ALL
            .into_iter()
            .find(|anchor| anchor.as_str().eq_ignore_ascii_case(name))
    }
}

impl fmt::Display for HelpAnchor {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "#{}", self.as_str())
    }
}

/// Help anchor of the About dialog's help button (65662).
pub const ABOUT_HELP_ANCHOR: HelpAnchor = HelpAnchor::Settings;
/// Help anchor for the Start-options dialog (`#startoptions`; the original
/// created `$BTHELPGLOBAL` at 65059 but had no handler for it).
pub const GLOBAL_HELP_ANCHOR: HelpAnchor = HelpAnchor::StartOptions;

/// Help file resolution result (`INFOBOX` 68268–68274).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelpFile {
    /// Resolved HTML path.
    pub path: PathBuf,
    /// True when the requested language was missing and German was chosen.
    pub fallback_to_german: bool,
    /// Whether the returned file exists.
    pub exists: bool,
}

/// Find `html\<suffix>\modtool.htm`, tolerating case differences in the
/// directory name (the shipped directory is `html\Ger` while `$G_LANG_SUFFIX`
/// is `ger`; Windows hides this, case-sensitive filesystems do not).
fn help_file_for(app_dir: &Path, language: Language) -> PathBuf {
    if let Ok(entries) = fs::read_dir(app_dir.join("html")) {
        let mut matches: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .filter(|entry| {
                entry
                    .file_name()
                    .to_str()
                    .is_some_and(|name| name.eq_ignore_ascii_case(language.suffix()))
            })
            .map(|entry| entry.path().join("modtool.htm"))
            .filter(|candidate| candidate.is_file())
            .collect();
        matches.sort();
        if let Some(found) = matches.into_iter().next() {
            return found;
        }
    }
    // No matching directory (or no readable html dir): return the canonical
    // path so callers can report the missing location.
    html_home_path(app_dir, language)
}

/// Resolve the local help page for `language`, falling back to the German
/// page like `INFOBOX` (68270–68272).
///
/// `SHOWFIRSTRUN` (54999) did not have this fallback; applying it there too
/// is a deliberate fix. If neither file exists, `exists == false` and the
/// requested path is returned.
pub fn resolve_help_file(app_dir: &Path, language: Language) -> HelpFile {
    let current = help_file_for(app_dir, language);
    if current.is_file() {
        return HelpFile {
            path: current,
            fallback_to_german: false,
            exists: true,
        };
    }
    if language != Language::German {
        let german = help_file_for(app_dir, Language::German);
        if german.is_file() {
            return HelpFile {
                path: german,
                fallback_to_german: true,
                exists: true,
            };
        }
    }
    HelpFile {
        path: current,
        fallback_to_german: false,
        exists: false,
    }
}

/// A resolved local help destination plus its toolbar fragment.
///
/// The embedded IE COM object is gone; a WebView or the system browser can
/// load [`Self::file`] and jump to [`Self::tag`], or use [`Self::uri`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelpTarget {
    /// Local HTML file (`html\<lang>\modtool.htm`).
    pub file: PathBuf,
    /// Known anchor, when the fragment was recognised.
    pub anchor: Option<HelpAnchor>,
    /// Fragment text without `#` (empty for the bare page).
    pub tag: String,
    /// `file:///...` URL including `#fragment` (`_IENavigate` replacement).
    pub uri: String,
}

impl HelpTarget {
    /// The fragment with a leading `#`, if any.
    pub fn fragment(&self) -> Option<String> {
        if self.tag.is_empty() {
            None
        } else {
            Some(format!("#{}", self.tag))
        }
    }
}

/// Build a `file://` URL for a local path, percent-encoding everything except
/// RFC 3986 unreserved characters, `/` and `:`.
pub fn file_url(path: &Path) -> String {
    let raw = path.to_string_lossy().replace('\\', "/");
    let mut url = String::from("file://");
    let mut encoded = String::new();
    for byte in raw.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~' | b'/' | b':') {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    if raw.starts_with('/') {
        url.push_str(&encoded);
    } else {
        url.push('/');
        url.push_str(&encoded);
    }
    url
}

/// Resolve `anchor` against the help page for `language`.
pub fn help_target(app_dir: &Path, language: Language, anchor: HelpAnchor) -> HelpTarget {
    let file = resolve_help_file(app_dir, language).path;
    let tag = anchor.as_str().to_owned();
    let uri = format!("{}#{}", file_url(&file), tag);
    HelpTarget {
        file,
        anchor: Some(anchor),
        tag,
        uri,
    }
}
