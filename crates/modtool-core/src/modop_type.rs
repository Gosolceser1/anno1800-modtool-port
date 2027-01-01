//! The six canonical Anno 1800 ModOp `Type` spellings.
//!
//! The Anno Mod Loader documentation and its `modops7.json`/`modops8.json`
//! checker data list exactly these six values: `add`, `addNextSibling`,
//! `addPrevSibling`, `remove`, `replace`, `merge`. Every writer of the port
//! takes its `Type` spelling from here, so no writer holds a spelling of its
//! own. Readers compare without regard to ASCII case, because the loader
//! accepts every casing and mods in the wild use older spellings such as
//! `Replace`, `AddNextSibling`, `addnextSibling` and `addprevsibling`.

/// `Type="add"`
pub const ADD: &str = "add";
/// `Type="addNextSibling"`
pub const ADD_NEXT_SIBLING: &str = "addNextSibling";
/// `Type="addPrevSibling"`
pub const ADD_PREV_SIBLING: &str = "addPrevSibling";
/// `Type="remove"`
pub const REMOVE: &str = "remove";
/// `Type="replace"`
pub const REPLACE: &str = "replace";
/// `Type="merge"`
pub const MERGE: &str = "merge";

/// The six canonical spellings in documentation order.
pub const ALL: [&str; 6] = [
    ADD,
    ADD_NEXT_SIBLING,
    ADD_PREV_SIBLING,
    REMOVE,
    REPLACE,
    MERGE,
];

/// Exact, case-sensitive membership in the canonical set.
pub fn is_canonical(value: &str) -> bool {
    ALL.contains(&value)
}

/// The loader's rule for reading `Type`: ASCII case does not matter.
pub fn is_type(actual: &str, expected: &str) -> bool {
    actual.eq_ignore_ascii_case(expected)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_six_names_are_exact_and_unique() {
        assert_eq!(
            ALL,
            [
                "add",
                "addNextSibling",
                "addPrevSibling",
                "remove",
                "replace",
                "merge"
            ]
        );
        for name in ALL {
            assert!(is_canonical(name), "{name}");
        }
        for old in [
            "Add",
            "AddNextSibling",
            "addnextsibling",
            "addnextSibling",
            "addprevsibling",
            "Replace",
            "Remove",
            "Merge",
        ] {
            assert!(!is_canonical(old), "{old}");
            assert!(ALL.iter().any(|name| is_type(old, name)), "{old}");
        }
    }
}
