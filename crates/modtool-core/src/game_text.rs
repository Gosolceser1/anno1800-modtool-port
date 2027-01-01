//! What stands in the text files of the game without being a text.

/// Whether `text` is the game's mark for a text that was never written.
///
/// The English text file of the game holds 1,013 entries like `§--192423--§`; the number is
/// the entry's own, and in the file the sign is encoded twice, so it reads `Â§--192423--Â§`.
/// The German file has a real text or no entry for the same objects. The mark is no name: an
/// object that has nothing else is an object without a text. (Counted in the game's files on
/// 2027-01-01; the original shows the mark as the name.)
pub fn is_placeholder(text: &str) -> bool {
    let text = text.trim();
    ["Â§", "§"].into_iter().any(|sign| {
        text.strip_prefix(sign)
            .and_then(|rest| rest.strip_suffix(sign))
            .and_then(|rest| rest.strip_prefix("--"))
            .and_then(|rest| rest.strip_suffix("--"))
            .is_some_and(|number| {
                !number.is_empty() && number.bytes().all(|digit| digit.is_ascii_digit())
            })
    })
}

#[cfg(test)]
mod tests {
    use super::is_placeholder;

    #[test]
    fn the_mark_of_the_game_is_told_from_a_text() {
        assert!(is_placeholder("Â§--192423--Â§"));
        assert!(is_placeholder("§--192423--§"));
        assert!(is_placeholder("  Â§--7--Â§\r\n"));
        for text in [
            "",
            "192423",
            "§----§",
            "§--x--§",
            "§--192423--",
            "Costs §--5--§ coins",
            "Invalid Special Char, please only use any of: §$&",
        ] {
            assert!(!is_placeholder(text), "{text:?}");
        }
    }
}
