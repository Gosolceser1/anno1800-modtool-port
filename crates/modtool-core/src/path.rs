use std::fmt;
use std::path::PathBuf;

use thiserror::Error;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum SafePathError {
    #[error("archive entry path is empty")]
    Empty,
    #[error("archive entry path is absolute: {0:?}")]
    Absolute(String),
    #[error("archive entry path contains a parent-directory segment: {0:?}")]
    Parent(String),
    #[error("archive entry path contains a Windows drive/stream separator: {0:?}")]
    Colon(String),
    #[error("archive entry path contains an unsafe character for a portable file name: {0:?}")]
    Character(String),
    #[error("archive entry path uses a Windows-reserved file name: {0:?}")]
    ReservedName(String),
    #[error("archive entry path has a component ending in a dot or space: {0:?}")]
    TrailingDotOrSpace(String),
}

/// A validated archive-relative path that is safe to join beneath a caller-chosen
/// extraction root. Parsing normalizes `\\` to `/`, ignores empty and `.`
/// components, and rejects `..`, absolute paths, drives/streams and names that
/// cannot be represented safely on Windows.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SafeRelativePath {
    components: Vec<String>,
}

impl SafeRelativePath {
    pub fn parse(raw: &str) -> Result<Self, SafePathError> {
        if raw.contains('\0') {
            return Err(SafePathError::Character(raw.to_owned()));
        }
        let normalized = raw.replace('\\', "/");
        if normalized.is_empty() {
            return Err(SafePathError::Empty);
        }
        if normalized.starts_with('/') {
            return Err(SafePathError::Absolute(raw.to_owned()));
        }
        if normalized.contains(':') {
            return Err(SafePathError::Colon(raw.to_owned()));
        }

        let mut components = Vec::new();
        for part in normalized.split('/') {
            if part.is_empty() || part == "." {
                continue;
            }
            if part == ".." {
                return Err(SafePathError::Parent(raw.to_owned()));
            }
            if part.ends_with('.') || part.ends_with(' ') {
                return Err(SafePathError::TrailingDotOrSpace(raw.to_owned()));
            }
            if part
                .chars()
                .any(|c| c.is_control() || matches!(c, '<' | '>' | '"' | '|' | '?' | '*'))
            {
                return Err(SafePathError::Character(raw.to_owned()));
            }
            let stem = part
                .split('.')
                .next()
                .unwrap_or_default()
                .trim_end_matches([' ', '.'])
                .to_ascii_uppercase();
            if is_windows_reserved_name(&stem) {
                return Err(SafePathError::ReservedName(raw.to_owned()));
            }
            components.push(part.to_owned());
        }
        if components.is_empty() {
            return Err(SafePathError::Empty);
        }
        Ok(Self { components })
    }

    pub fn components(&self) -> &[String] {
        &self.components
    }

    pub fn as_path(&self) -> PathBuf {
        let mut path = PathBuf::new();
        for component in &self.components {
            path.push(component);
        }
        path
    }

    pub fn as_slash_string(&self) -> String {
        self.components.join("/")
    }
}

/// `raw` as one file name: characters that Windows does not allow become `_`,
/// dots and spaces at the end go. An empty name becomes `fallback`.
pub fn safe_file_name(raw: &str, fallback: &str) -> String {
    let name: String = raw
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let name = name.trim_end_matches([' ', '.']);
    if name.is_empty() {
        fallback.to_owned()
    } else if SafeRelativePath::parse(name).is_err() {
        format!("_{name}")
    } else {
        name.to_owned()
    }
}

fn is_windows_reserved_name(stem: &str) -> bool {
    matches!(stem, "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.as_bytes()[3].is_ascii_digit()
            && stem.as_bytes()[3] != b'0')
}

impl fmt::Display for SafeRelativePath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.as_slash_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_becomes_a_file_name() {
        for (raw, name) in [
            ("Baumwollweberei", "Baumwollweberei"),
            ("Möbel/Tisch", "Möbel_Tisch"),
            ("a:b*c?", "a_b_c_"),
            ("Name.", "Name"),
            ("CON", "_CON"),
            ("com1.txt", "_com1.txt"),
            ("..", "other"),
            ("", "other"),
        ] {
            assert_eq!(safe_file_name(raw, "other"), name);
        }
    }

    #[test]
    fn accepts_normal_archive_paths() {
        let p = SafeRelativePath::parse("data/config/assets.xml").unwrap();
        assert_eq!(p.as_slash_string(), "data/config/assets.xml");
        assert_eq!(
            p.as_path(),
            PathBuf::from("data").join("config").join("assets.xml")
        );
        let p = SafeRelativePath::parse(r"data\config\assets.xml").unwrap();
        assert_eq!(p.as_slash_string(), "data/config/assets.xml");
        assert_eq!(
            SafeRelativePath::parse("a//./b").unwrap().as_slash_string(),
            "a/b"
        );
    }

    #[test]
    fn rejects_escaping_and_platform_hazards() {
        for raw in [
            "",
            "/",
            "/etc/passwd",
            "../secret",
            "..\\secret",
            "a/../../b",
            "C:\\Windows\\system.ini",
            "file.txt:stream",
            "a/\u{0}b",
            "a/CON",
            "a/NUL.txt",
            "a/COM1",
            "a/LPT9.log",
            "a/name.",
            "a/name ",
            "a/<bad>",
            "a/star*",
        ] {
            assert!(
                SafeRelativePath::parse(raw).is_err(),
                "should reject {raw:?}"
            );
        }
    }

    #[test]
    fn allows_non_reserved_names() {
        assert!(SafeRelativePath::parse("console/notes.txt").is_ok());
        assert!(SafeRelativePath::parse("COM10.txt").is_ok());
        assert!(SafeRelativePath::parse("normal.file.name").is_ok());
    }
}
