//! Which files the user wants. All names count in lower case.
use std::borrow::Cow;
use std::collections::BTreeSet;

/// A choice that is ready to take. What it names are folders and types, no values of a game.
#[derive(Debug, PartialEq, Eq)]
pub struct Profile {
    pub name: &'static str,
    pub about: &'static str,
    folders: &'static [&'static str],
    without: &'static [&'static str],
    types: &'static [&'static str],
    archives: &'static [&'static str],
    is_changed_only: bool,
}

impl Profile {
    /// What it takes, in words.
    pub fn summary(&self) -> String {
        let lists = [
            ("include ", self.folders.join(", ")),
            ("not ", self.without.join(", ")),
            ("types ", self.types.join(",")),
            ("archives ", self.archives.join(",")),
        ];
        let mut parts: Vec<String> = lists
            .into_iter()
            .filter(|own| !own.1.is_empty())
            .map(|own| own.0.to_string() + &own.1)
            .collect();
        if self.is_changed_only {
            parts.push("only files a patch added or changed".into());
        }
        if parts.is_empty() { "everything".into() } else { parts.join("; ") }
    }
}

/// An empty list means no limit. A folder can also be a file or a pattern: `*` is any text, also over several folders, `?` one
/// letter, `[ab]` one of these and `[!ab]` none of them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Choice {
    /// A file is wanted that one of these takes; none: no limit. With one that takes only what is new, all give only that.
    pub profiles: Vec<&'static Profile>,
    pub folders: Vec<String>,
    pub without: Vec<String>,
    /// Without the dot.
    pub types: Vec<String>,
    pub without_types: Vec<String>,
    /// `ui`, `ui.rda` or `ui*`.
    pub archives: Vec<String>,
    /// None of these.
    pub without_archives: Vec<String>,
    /// Only what a patch added or replaced.
    pub is_changed_only: bool,
    /// Just these files, in lower case, as far as the rest allows them. None: no limit.
    pub files: Option<BTreeSet<String>>,
    /// The least and the most bytes of a file.
    pub sizes: [Option<u64>; 2],
    /// From when to when it was made, in seconds since 1970. One that does not say it is always wanted.
    pub times: [Option<u64>; 2],
    /// Folders at the front of a path that it does not have where it is extracted.
    pub drops: String,
}

/// Whether *letter* is what stands at *at* in *pattern* (not `*`), and where the pattern goes on.
fn takes(pattern: &[u8], at: usize, letter: char) -> Option<usize> {
    let own = letter_at(pattern, at)?;
    let inside = at + 1 + usize::from(pattern.get(at + 1) == Some(&b'!'));
    // The first letter of a set can be `]` itself.
    let end =
        pattern.iter().skip(inside + 1).position(|&one| one == b']').map(|end| end + inside + 1);
    match (own, end) {
        ('?', _) => Some(at + 1),
        ('[', Some(end)) => {
            let set: Vec<char> = String::from_utf8_lossy(&pattern[inside..end]).chars().collect();
            let (mut at_set, mut is_in) = (0, false);
            while at_set < set.len() {
                let is_range = at_set + 2 < set.len() && set[at_set + 1] == '-';
                let last = if is_range { set[at_set + 2] } else { set[at_set] };
                is_in |= (set[at_set]..=last).contains(&letter);
                at_set += if is_range { 3 } else { 1 };
            }
            (is_in != (inside == at + 2)).then_some(end + 1)
        }
        _ => (own == letter).then_some(at + own.len_utf8()),
    }
}

/// The letter that begins at that byte of a valid text.
fn letter_at(text: &[u8], at: usize) -> Option<char> {
    let own = *text.get(at)?;
    if own < 0x80 {
        return Some(own as char);
    }
    std::str::from_utf8(&text[at..]).ok()?.chars().next()
}

/// Whether the whole *text* is as *pattern* says, both in lower case.
pub fn is_like(text: &str, pattern: &str) -> bool {
    let (text, pattern) = (text.as_bytes(), pattern.as_bytes());
    let (mut at, mut sign) = (0, 0);
    // Behind the last `*`, and what of the text it has taken: only that one ever has to take more.
    let mut star: Option<(usize, usize)> = None;
    while let Some(letter) = letter_at(text, at) {
        if pattern.get(sign) == Some(&b'*') {
            sign += 1;
            star = Some((sign, at));
        } else if let Some(next) = takes(pattern, sign, letter) {
            (at, sign) = (at + letter.len_utf8(), next);
        } else {
            let Some((behind, taken)) = star else { return false };
            let taken = taken + letter_at(text, taken).map_or(1, char::len_utf8);
            star = Some((behind, taken));
            (at, sign) = (taken, behind);
        }
    }
    pattern[sign..].iter().all(|&own| own == b'*')
}

fn has_signs(pattern: &str) -> bool {
    pattern.contains(['*', '?', '['])
}

/// Whether *name* is that file or below that folder.
fn is_in(name: &str, folder: &str) -> bool {
    let mut folder = Cow::Borrowed(folder.trim());
    if folder.contains(|own: char| own == '\\' || !own.is_ascii() || own.is_ascii_uppercase()) {
        folder = folder.replace('\\', "/").to_lowercase().into();
    }
    let folder = folder.trim_matches('/');
    if has_signs(folder) {
        return is_like(name, folder) || is_like(name, &format!("{folder}/*"));
    }
    !folder.is_empty()
        && name.strip_prefix(folder).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

fn is_archive(name: &str, wanted: &str) -> bool {
    let (name, wanted) = (name.to_lowercase(), wanted.trim().to_lowercase());
    is_like(&name, &wanted) || is_like(name.strip_suffix(".rda").unwrap_or(&name), &wanted)
}

fn has_type<T: AsRef<str>>(name: &str, types: &[T]) -> bool {
    let own = super::kind_of(name);
    types.iter().any(|kind| kind.as_ref().trim().trim_start_matches('.').eq_ignore_ascii_case(&own))
}

/// The rule that a profile and the user's own lists share.
fn allows<T: AsRef<str>>(name: &str, folders: &[T], without: &[T], types: &[T]) -> bool {
    let is_below = |all: &[T]| all.iter().any(|folder| is_in(name, folder.as_ref()));
    (types.is_empty() || has_type(name, types))
        && (folders.is_empty() || is_below(folders))
        && !is_below(without)
}

impl Choice {
    /// Leaves out what is not between two archives of *all*, which stand in the order in which they
    /// are read: the first of them itself is out as well, the last is in.
    pub fn only_between(
        &mut self,
        all: &[&str],
        after: Option<&str>,
        until: Option<&str>,
    ) -> Result<(), String> {
        let at = |wanted: &str| {
            let found = all.iter().position(|own| is_archive(own, wanted));
            found.ok_or_else(|| format!("no archive is called {wanted}"))
        };
        let first = after.map(at).transpose()?.map_or(0, |own| own + 1);
        let end = until.map(at).transpose()?.map_or(all.len(), |own| own + 1);
        if first >= end {
            return Err("the first of the two archives does not come before the second".into());
        }
        let out = all[..first].iter().chain(&all[end..]);
        self.without_archives.extend(out.map(|own| own.to_string()));
        Ok(())
    }

    /// Where the file *name* is below the folder that it is extracted to.
    pub fn short<'a>(&self, name: &'a str) -> &'a str {
        let front = self.drops.trim_matches(['/', '\\']);
        let Some((own, rest)) = name.split_at_checked(front.len()) else { return name };
        let same = |(one, other): (u8, u8)| {
            one.eq_ignore_ascii_case(&other) || [one, other].iter().all(|own| b"/\\".contains(own))
        };
        let is_it = !front.is_empty() && own.bytes().zip(front.bytes()).all(same);
        let rest = rest.strip_prefix(['/', '\\']).filter(|own| is_it && !own.is_empty());
        rest.unwrap_or(name)
    }

    /// Whether a file of the game with that *name*, whatever its size and time, is wanted.
    pub fn wants_file(&self, name: &str) -> bool {
        self.wants(&name.replace('\\', "/").to_lowercase())
    }

    /// The parts of a line of types or archives as the user writes it: "dds, .cfg;rdm".
    pub fn parts(line: &str) -> Vec<String> {
        let parts =
            line.split(|letter: char| letter.is_whitespace() || matches!(letter, ',' | ';'));
        parts.filter(|part| !part.is_empty()).map(str::to_string).collect()
    }

    pub fn is_changed_only(&self) -> bool {
        self.is_changed_only || self.profiles.iter().any(|own| own.is_changed_only)
    }

    /// Whether it matters which archive a file is in.
    pub(super) fn needs_archives(&self) -> bool {
        let ready = self.profiles.iter().any(|own| !own.archives.is_empty());
        let named = !self.archives.is_empty() || !self.without_archives.is_empty();
        ready || named || self.is_changed_only()
    }

    pub fn wants_archive(&self, name: &str) -> bool {
        let own =
            self.archives.is_empty() || self.archives.iter().any(|wanted| is_archive(name, wanted));
        let is_out = self.without_archives.iter().any(|own| is_archive(name, own));
        let has =
            |all: &[&str]| all.is_empty() || all.iter().any(|wanted| is_archive(name, wanted));
        let is_ready =
            self.profiles.is_empty() || self.profiles.iter().any(|own| has(own.archives));
        own && !is_out && is_ready
    }

    fn is_ready(&self, takes: impl Fn(&Profile) -> bool) -> bool {
        self.profiles.is_empty() || self.profiles.iter().any(|own| takes(own))
    }

    /// *name* is in lower case.
    pub(super) fn wants(&self, name: &str) -> bool {
        self.files.as_ref().is_none_or(|own| own.contains(name))
            && self.is_ready(|own| allows(name, own.folders, own.without, own.types))
            && allows(name, &self.folders, &self.without, &self.types)
            && !has_type(name, &self.without_types)
    }

    /// Whether one of that size and time is.
    pub(super) fn wants_like(&self, size: u64, time: u64) -> bool {
        let is_in = |own: u64, [least, most]: [Option<u64>; 2]| {
            least.is_none_or(|least| own >= least) && most.is_none_or(|most| own <= most)
        };
        is_in(size, self.sizes) && (time == 0 || is_in(time, self.times))
    }

    /// The same whatever type it is.
    pub(super) fn wants_inside(&self, name: &str) -> bool {
        self.files.as_ref().is_none_or(|own| own.contains(name))
            && self.is_ready(|own| allows(name, own.folders, own.without, &[]))
            && allows(name, &self.folders, &self.without, &[])
    }
}

pub const PROFILES: [Profile; 14] = [
    Profile {
        name: "all",
        about: "the whole merged game view",
        folders: &[],
        without: &[],
        types: &[],
        archives: &[],
        is_changed_only: false,
    },
    Profile {
        name: "blender",
        about: "Blender object editing: .cfg buildings/props with .rdm models, .ifo blockers, .fc \
                feedback, .pfx particles and .dds textures",
        folders: &[
            "data/graphics",
            "data/*/graphics",
            "data/*/props",
            "data/props",
            "data/grand_gallery",
            "shared",
            "data/base/config",
            "data/config",
        ],
        without: &[],
        types: &["bfg", "cf7", "cfg", "dds", "fc", "ifo", "pfx", "png", "prp", "rdm", "tga"],
        archives: &[],
        is_changed_only: false,
    },
    Profile {
        name: "blender-islands",
        about: "Blender island import: blender profile plus .a7m payloads, map images, terrain meshes and \
                the assets/templates XML",
        folders: &[
            "data/graphics",
            "data/*/graphics",
            "data/*/props",
            "data/props",
            "data/grand_gallery",
            "shared",
            "data/base/config",
            "data/config",
            "data/*/provinces",
            "data/sessions",
        ],
        without: &[],
        types: &[
            "a7m", "a7minfo", "a7t", "a7te", "a7tinfo", "bfg", "cfg", "dds", "fc", "ifo", "pfx",
            "png", "prp", "rdm", "tga", "tmc", "xml",
        ],
        archives: &[],
        is_changed_only: false,
    },
    Profile {
        name: "models",
        about: "model geometry, materials and their config files",
        folders: &[
            "data/graphics",
            "data/*/graphics",
            "data/*/props",
            "data/props",
            "data/grand_gallery",
            "shared",
        ],
        without: &[],
        types: &["bfg", "cf7", "cfg", "dds", "fc", "ifo", "prp", "rdm"],
        archives: &[],
        is_changed_only: false,
    },
    Profile {
        name: "textures",
        about: "all shipped image formats",
        folders: &["data/graphics", "data/ui", "shared"],
        without: &[],
        types: &["dds", "exr", "hdr", "png", "tga"],
        archives: &[],
        is_changed_only: false,
    },
    Profile {
        name: "shaders",
        about: "shader sources and compiled variants",
        folders: &["data/shaders"],
        without: &[],
        types: &[],
        archives: &[],
        is_changed_only: false,
    },
    Profile {
        name: "ui",
        about: "UI screens, textures and the UI studio documents",
        folders: &["data/ui"],
        without: &["filebrowsercache"],
        types: &[],
        archives: &[],
        is_changed_only: false,
    },
    Profile {
        name: "islands",
        about: "island bundles, map images and terrain data",
        folders: &["data/*/provinces", "data/sessions"],
        without: &[],
        types: &["a7m", "a7me", "a7minfo", "a7t", "a7te", "a7tinfo", "ctt", "dds", "png", "tmc"],
        archives: &[],
        is_changed_only: false,
    },
    Profile {
        name: "audio",
        about: "sound banks and audio metadata",
        folders: &["data/sound"],
        without: &[],
        types: &["bnk", "json", "wem"],
        archives: &[],
        is_changed_only: false,
    },
    Profile {
        name: "config",
        about: "game configuration, assets, properties and templates",
        folders: &["data/base/config", "data/config", "shared/config", "shared/base/config"],
        without: &[],
        types: &["cfg", "csv", "ini", "json", "txt", "xml", "yaml", "yml"],
        archives: &[],
        is_changed_only: false,
    },
    Profile {
        name: "scripts",
        about: "lua and python scripting layer",
        folders: &["data/script"],
        without: &[],
        types: &["a8s", "bat", "json", "lua", "py", "txt"],
        archives: &[],
        is_changed_only: false,
    },
    Profile {
        name: "video",
        about: "intro and cutscene video",
        folders: &["data/ui/video", "data/video"],
        without: &[],
        types: &["bik", "bk2", "mp4", "srt"],
        archives: &[],
        is_changed_only: false,
    },
    Profile {
        name: "patches",
        about: "only files a patch archive added or replaced, as new",
        folders: &[],
        without: &[],
        types: &[],
        archives: &[],
        is_changed_only: true, // a kept choice of this name must not become the whole game
    },
    Profile {
        name: "new",
        about: "only files a patch archive added or replaced",
        folders: &[],
        without: &[],
        types: &[],
        archives: &[],
        is_changed_only: true,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_are_those_that_users_know() {
        let all = [
            ("a/b/c.cfg", "a/*.cfg", true),
            ("a/b", "a/?", true),
            ("ab", "a[!a-c]", false),
            ("ad", "a[!a-c]", true),
            ("a-", "a[-x]", true),
            ("a[", "a[", true),
            ("a]", "a[]]", true),
            ("a/ü/b/ü.x", "*/?/b/*[ü].x", true),
            ("aab", "*ab", true),
            ("abab", "*a[!b]*", false),
            ("", "**", true),
        ];
        for (text, pattern, is_so) in all {
            assert_eq!(is_like(text, pattern), is_so, "{text} {pattern}");
        }
    }

    #[test]
    fn a_choice_has_folders_types_and_archives() {
        let own = Choice {
            folders: vec!["Data\\Graphics\\".into(), "data/*/props".into()],
            without: vec!["data/graphics/ui".into()],
            types: Choice::parts(".CFG; rdm,dds"),
            without_types: Choice::parts("dds"),
            archives: Choice::parts("data1, ui*"),
            ..Choice::default()
        };
        let wanted = ["data/graphics/a.cfg", "data/dlc01/props/x/b.rdm"];
        let others = [
            "data/graphicsx/a.cfg",
            "data/graphics/ui/a.cfg",
            "data/graphics/a.dds",
            "data/graphics/a",
        ];
        assert!(
            wanted.iter().all(|name| own.wants(name)) && !others.iter().any(|name| own.wants(name))
        );
        assert_eq!(
            ["Data1.rda", "data10.rda", "ui_2.rda"].map(|name| own.wants_archive(name)),
            [true, false, true]
        );
        let own =
            Choice { sizes: [Some(10), Some(20)], times: [Some(5), None], ..Choice::default() };
        let is_so = [(10, 5), (20, 0), (9, 5), (21, 5), (15, 4)]
            .map(|(size, time)| own.wants_like(size, time));
        assert_eq!(is_so, [true, true, false, false, false]);
        assert!(Choice::default().wants("x") && Choice::default().wants_archive("y.rda"));
    }

    #[test]
    fn several_ready_choices_are_joined() {
        let of = |names: &[&str]| Choice {
            profiles: PROFILES.iter().filter(|own| names.contains(&own.name)).collect(),
            ..Choice::default()
        };
        let all =
            ["data/ui/a.dds", "data/sessions/b.a7m", "data/sound/c.wem", "filebrowsercache/d.dat"];
        let taken = |own: &Choice| all.map(|name| own.wants_file(name));
        assert_eq!(taken(&of(&["ui"])), [true, false, false, false]);
        assert_eq!(taken(&of(&["islands"])), [false, true, false, false]);
        assert_eq!(taken(&of(&["ui", "islands"])), [true, true, false, false]);
        assert_eq!(taken(&of(&[])), [true; 4]);
        let less = Choice { without: vec!["data/sessions".into()], ..of(&["ui", "islands"]) };
        assert_eq!(taken(&less), [true, false, false, false]);
        assert!(!of(&["ui"]).is_changed_only() && of(&["ui", "new"]).is_changed_only());
    }

    #[test]
    fn a_stretch_of_archives_leaves_out_the_others() {
        let all = ["data0.rda", "data1.rda", "data2.rda", "data3.rda"];
        let own = |after, until| {
            let mut own = Choice::default();
            own.only_between(&all, after, until)
                .map(|()| all.iter().filter(|one| own.wants_archive(one)).count())
        };
        assert_eq!(own(Some("data0"), Some("DATA2.rda")), Ok(2));
        assert_eq!((own(None, Some("data0")), own(Some("data2"), None)), (Ok(1), Ok(1)));
        assert!(own(Some("data2"), Some("data1")).is_err() && own(Some("x"), None).is_err());
    }
}
