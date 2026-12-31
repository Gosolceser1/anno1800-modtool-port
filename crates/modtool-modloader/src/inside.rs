//! The one gate for every path that a mod names (`File` of an `<Include>`, the files that a .cfg
//! names, a `modinfo.json`, what lies in its folder): it stays inside the folder of the mod, or it is
//! refused and told. Mods come from strangers. What they name in the game itself is looked up among
//! the names of the game's files and is no path of the disk.
//!
//! The text is judged before the disk is asked, as asking for `\\server\x` already calls that
//! computer. Links are followed by hand, one at a time, for the same reason. What a .zip has in it
//! is judged by `disk`, where nothing can be a link.
use std::fs;
use std::path::{Component, Path, PathBuf};

/// How every refusal begins, for those who read the report.
pub const REFUSED: &str = "refused: reaches outside the mod";
/// The names that Windows keeps for devices, in every folder and with any ending.
const DEVICES: [&str; 6] = ["con", "prn", "aux", "nul", "conin$", "conout$"];
/// So many links after each other, as Windows does.
const MOST_LINKS: usize = 63;

fn is_device(part: &str) -> bool {
    let own = part
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_lowercase();
    let is_numbered = |name: &str| {
        let number = own
            .strip_prefix(name)
            .map(|own| own.chars().collect::<Vec<_>>());
        number.is_some_and(|own| matches!(own[..], ['0'..='9' | '¹' | '²' | '³']))
    };
    DEVICES.contains(&own.as_str()) || is_numbered("com") || is_numbered("lpt")
}

/// The parts of *named*, with `..` and without `.`. Err: it is no path inside of a folder.
fn parts(named: &str) -> Result<Vec<&str>, &'static str> {
    if named.starts_with(['/', '\\']) {
        return Err("it begins at the root of a drive or names another computer");
    }
    if named.contains(':') {
        return Err("it names a drive");
    }
    if named.contains(|own: char| own.is_control()) {
        return Err("it has a sign that no name has");
    }
    let mut found = Vec::new();
    for part in named.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => found.push(part),
            // Windows leaves dots and spaces at an end away: `.. ` can come out as `..`.
            _ if part.trim_end_matches(['.', ' ']).is_empty() => {
                return Err("it has a name of dots");
            }
            _ if is_device(part) => return Err("it names a device"),
            _ => found.push(part),
        }
    }
    Ok(found)
}

/// Whether *named* is no path inside of a folder, whatever that folder is, and why.
pub fn refuses(named: &str) -> Option<String> {
    let mut depth = 0_i32;
    let why = match parts(named) {
        Err(why) => why,
        Ok(own) => {
            let leaves = own.iter().any(|own| {
                depth += if *own == ".." { -1 } else { 1 };
                depth < 0
            });
            leaves.then_some("it leads out with ..")?
        }
    };
    Some(format!("{REFUSED}: {named}: {why}"))
}

/// Where the file *named* is, counted from the folder *from*, both inside of *root*. Err: it is not.
pub fn within(root: &Path, from: &Path, named: &str) -> Result<PathBuf, String> {
    let told = |why: &str| format!("{REFUSED}: {named}: {why}");
    let mut inside: Vec<String> = Vec::new();
    for part in from
        .strip_prefix(root)
        .map_err(|_| told("it is asked for from outside"))?
        .components()
    {
        match part {
            Component::Normal(own) => inside.push(own.to_string_lossy().into_owned()),
            Component::CurDir => {}
            _ => return Err(told("it is asked for from outside")),
        }
    }
    for part in parts(named).map_err(told)? {
        if part != ".." {
            inside.push(part.into());
        } else if inside.pop().is_none() {
            return Err(told("it leads out with .."));
        }
    }
    let path = inside
        .iter()
        .fold(root.to_path_buf(), |to, own| to.join(own));
    if is_real(root, &path) {
        Ok(path)
    } else {
        Err(told("a link leads out"))
    }
}

/// Whether *path*, found in the folder *root*, really is in it: no link on the way leads out.
pub fn is_real(root: &Path, path: &Path) -> bool {
    // The folder itself may be reached by links: somebody asked for it by that name.
    let real = fs::canonicalize(root).ok().map(|own| plain(&own));
    let roots: Vec<PathBuf> = std::iter::once(plain(root)).chain(real).collect();
    let Ok(rest) = path.strip_prefix(root) else {
        return false;
    };
    let mut rest: Vec<String> = names(rest);
    let mut links = 0;
    'again: loop {
        let mut at = root.to_path_buf();
        for (step, part) in rest.iter().enumerate() {
            let around = at.clone();
            at.push(part);
            // Nothing is there, or it is in a .zip.
            let Ok(about) = fs::symlink_metadata(&at) else {
                return true;
            };
            if !about.file_type().is_symlink() {
                continue;
            }
            links += 1;
            let Ok(to) = fs::read_link(&at) else {
                return false;
            };
            let Some(to) = folded(&plain(&around.join(to))) else {
                return false;
            };
            let Some(inner) = roots.iter().find_map(|own| below(own, &to)) else {
                return false;
            };
            if links > MOST_LINKS {
                return false;
            }
            rest = inner
                .into_iter()
                .chain(rest[step + 1..].iter().cloned())
                .collect();
            continue 'again;
        }
        return true;
    }
}

/// Whether *path* itself is a link.
pub fn is_link(path: &Path) -> bool {
    // Nothing else is asked first: every other question about a link goes where it leads. What lies in
    // a .zip is not found so, and is none.
    fs::symlink_metadata(path).is_ok_and(|own| own.file_type().is_symlink())
}

fn names(path: &Path) -> Vec<String> {
    path.components()
        .map(|own| own.as_os_str().to_string_lossy().into_owned())
        .collect()
}

/// `\\?\C:\x` as `C:\x`: both are said for the same.
fn plain(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(own) if own.as_bytes().get(1) == Some(&b':') => own.into(),
        _ => path.into(),
    }
}

/// *path* without `.` and `..`.
fn folded(path: &Path) -> Option<PathBuf> {
    let mut found = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir if !found.pop() => return None,
            Component::ParentDir => {}
            own => found.push(own),
        }
    }
    Some(found)
}

/// What follows *root* in *path*, in capitals or not.
fn below(root: &Path, path: &Path) -> Option<Vec<String>> {
    let (root, path) = (names(root), names(path));
    let is_in = root.len() <= path.len()
        && root
            .iter()
            .zip(&path)
            .all(|own| own.0.to_lowercase() == own.1.to_lowercase());
    is_in.then(|| path[root.len()..].to_vec())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A folder at *at* that is really the one at *to*. Everybody may make one (a junction).
    pub(crate) fn link(at: &Path, to: &Path) {
        let mut own = std::process::Command::new("cmd");
        // `/x` would be a switch to it.
        let [at, to] = [at, to].map(|own| own.to_string_lossy().replace('/', "\\"));
        let done = own.args(["/c", "mklink", "/J", &at, &to]).output().unwrap();
        assert!(
            done.status.success(),
            "{}",
            String::from_utf8_lossy(&done.stderr)
        );
    }

    /// Every way out by the text alone.
    pub(crate) const WAYS: [&str; 16] = [
        "../secret.xml",
        "a/../../secret.xml",
        "..\\secret.xml",
        "a/.. /.. /secret.xml",
        ".../secret.xml",
        "C:/secret.xml",
        "C:secret.xml",
        "a.xml:stream",
        "/secret.xml",
        "\\secret.xml",
        "//server/share/secret.xml",
        "\\\\server\\share\\secret.xml",
        "\\\\?\\C:\\secret.xml",
        "\\\\.\\pipe\\x",
        "a/NUL.xml",
        "com1",
    ];

    #[test]
    fn no_text_leads_out() {
        let root = Path::new("C:/anno-none/mod");
        for own in WAYS {
            assert!(
                refuses(own).is_some_and(|told| told.starts_with(REFUSED)),
                "{own}"
            );
            assert!(within(root, root, own).unwrap_err().contains(own), "{own}");
        }
        for (own, wanted) in [
            ("./b.xml", "a/b.xml"),
            ("../b.xml", "b.xml"),
            ("c/d/../b.xml", "a/c/b.xml"),
        ] {
            assert_eq!(
                within(root, &root.join("a"), own).unwrap(),
                root.join(wanted)
            );
        }
        // The folder of the mod is the end, wherever the list lies.
        assert!(within(root, &root.join("a"), "../../mod/b.xml").is_err());
        assert!(within(root, Path::new("C:/anno-none"), "b.xml").is_err());
        assert!(refuses("a/console.xml").is_none() && refuses("a/../b.xml").is_none());
    }

    #[test]
    fn no_link_leads_out() {
        let place = std::env::temp_dir().join(format!("anno-inside-{}", std::process::id()));
        _ = fs::remove_dir_all(&place);
        let root = place.join("mod");
        fs::create_dir_all(root.join("in")).unwrap();
        fs::create_dir_all(place.join("private")).unwrap();
        fs::write(place.join("private/secret.xml"), "secret").unwrap();
        fs::write(root.join("in/own.xml"), "own").unwrap();
        link(&root.join("out"), &place.join("private"));
        link(&root.join("near"), &root.join("in"));
        link(&root.join("in/twice"), &root.join("out"));
        link(&place.join("as"), &root);
        let own = |root: &Path, name: &str| within(root, root, name);
        for name in [
            "out",
            "out/secret.xml",
            "OUT/none.xml",
            "in/twice/secret.xml",
            "near/twice/secret.xml",
        ] {
            assert!(
                own(&root, name).unwrap_err().ends_with("a link leads out"),
                "{name}"
            );
        }
        // One that stays inside is followed, and a folder that is itself reached by one is there.
        assert_eq!(
            fs::read(own(&root, "near/own.xml").unwrap()).unwrap(),
            b"own"
        );
        assert!(own(&place.join("as"), "near/own.xml").is_ok());
        assert!(own(&place.join("as"), "out/secret.xml").is_err());
        for own in ["mod/out", "mod/near", "mod/in/twice", "as"] {
            fs::remove_dir(place.join(own)).unwrap();
        }
        assert_eq!(
            fs::read(place.join("private/secret.xml")).unwrap(),
            b"secret"
        );
        fs::remove_dir_all(&place).unwrap();
    }
}
