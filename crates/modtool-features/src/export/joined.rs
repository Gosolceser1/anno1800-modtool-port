//! Operations that say the same for several objects become one with a list of GUIDs.
//!
//! The mod loader of Anno 1800 takes `GUID="1,2,3"` and does the operation for each of them, in
//! that order (proved on the real game file: `two_ways_of_writing_give_the_same_game` in
//! `modtool-modloader`). The original wrote one operation for each object, 56 alike for an item
//! in 56 reward pools.
//!
//! Only neighbours are joined, so the order of the operations stays what it was.

/// One operation at the top of a beautified `<ModOps>` text.
struct Op<'a> {
    /// The opening tag without its `GUID="…"`.
    opening: String,
    guid: &'a str,
    /// All after the opening tag's line.
    rest: &'a str,
    whole: &'a str,
}

const OPEN: &str = "  <ModOp ";
const CLOSE: &str = "  </ModOp>";

/// The text with neighbouring operations joined that differ in nothing but one plain GUID.
pub(super) fn join_alike(text: &str) -> String {
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut out = String::with_capacity(text.len());
    let mut held: Option<(Op<'_>, Vec<&str>)> = None;
    let flush = |held: &mut Option<(Op<'_>, Vec<&str>)>, out: &mut String| {
        let Some((op, guids)) = held.take() else {
            return;
        };
        if guids.len() == 1 {
            out.push_str(op.whole);
            return;
        }
        let first = op.whole.split(newline).next().unwrap_or_default();
        let old = format!("GUID=\"{}\"", op.guid);
        let new = format!("GUID=\"{}\"", guids.join(","));
        out.push_str(&first.replacen(&old, &new, 1));
        out.push_str(newline);
        out.push_str(op.rest);
    };
    let mut left = text;
    while !left.is_empty() {
        let Some((whole, after)) = next_op(left, newline) else {
            // A line that is no operation of ours.
            flush(&mut held, &mut out);
            let end = left
                .find(newline)
                .map_or(left.len(), |at| at + newline.len());
            out.push_str(&left[..end]);
            left = &left[end..];
            continue;
        };
        left = after;
        match (parse(whole, newline), &mut held) {
            (Some(op), Some((first, guids)))
                if op.opening == first.opening && op.rest == first.rest =>
            {
                guids.push(op.guid);
            }
            (Some(op), _) => {
                flush(&mut held, &mut out);
                let guid = op.guid;
                held = Some((op, vec![guid]));
            }
            (None, _) => {
                flush(&mut held, &mut out);
                out.push_str(whole);
            }
        }
    }
    flush(&mut held, &mut out);
    out
}

/// The operation `text` begins with, its line ends included, and what follows it.
fn next_op<'a>(text: &'a str, newline: &str) -> Option<(&'a str, &'a str)> {
    if !text.starts_with(OPEN) {
        return None;
    }
    let first = text.find(newline)?;
    // An operation on one line, with or without content, ends with that line.
    let line = text[..first].trim_end();
    if line.ends_with("/>") || line.ends_with("</ModOp>") {
        return Some(text.split_at(first + newline.len()));
    }
    let close = format!("{newline}{CLOSE}");
    let end = text.find(&close)? + close.len();
    let end = match text[end..].strip_prefix(newline) {
        Some(_) => end + newline.len(),
        None if text[end..].is_empty() => end,
        None => return None,
    };
    Some(text.split_at(end))
}

fn parse<'a>(whole: &'a str, newline: &str) -> Option<Op<'a>> {
    let (first, rest) = whole.split_once(newline)?;
    // Only an operation that is written over several lines, as the port writes them, and says
    // its GUID once.
    if first.contains("</ModOp>") || first.matches(" GUID=\"").count() != 1 {
        return None;
    }
    let at = first.find(" GUID=\"")?;
    let from = at + " GUID=\"".len();
    let len = first[from..].find('"')?;
    let guid = &first[from..from + len];
    if guid.is_empty() || !guid.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    // Only where the object is named by its GUID alone and a path below it.
    if rest.contains("<!--") {
        return None;
    }
    let opening = format!("{}{}", &first[..at], &first[from + len + 1..]);
    Some(Op {
        opening,
        guid,
        rest,
        whole,
    })
}

#[cfg(test)]
mod tests {
    use super::join_alike;

    fn op(guid: &str, weight: &str) -> String {
        format!(
            "  <ModOp Type=\"add\" GUID=\"{guid}\" Path=\"/Values/RewardPool/ItemsPool\">\r\n    <Item>\r\n      <Weight>{weight}</Weight>\r\n    </Item>\r\n  </ModOp>\r\n"
        )
    }

    #[test]
    fn neighbours_that_differ_only_in_the_guid_become_one() {
        let text = format!(
            "<ModOps>\r\n{}{}{}{}</ModOps>",
            op("1", "50"),
            op("2", "50"),
            op("3", "50"),
            op("4", "20")
        );
        let wanted = format!(
            "<ModOps>\r\n{}{}</ModOps>",
            op("1,2,3", "50"),
            op("4", "20")
        );
        assert_eq!(join_alike(&text), wanted);
    }

    #[test]
    fn the_order_of_the_operations_stays() {
        let other = "  <ModOp GUID=\"9\" Type=\"remove\" Path=\"/Values/X\" />\r\n";
        let text = format!(
            "<ModOps>\r\n{}{other}{}</ModOps>",
            op("1", "50"),
            op("2", "50")
        );
        assert_eq!(join_alike(&text), text);
    }

    /// An operation on one line with content once made the next operations part of it, and two
    /// such pairs became one: operations were lost.
    #[test]
    fn an_operation_on_one_line_takes_no_other_with_it() {
        let line = |guid: &str| {
            format!(
                "  <ModOp Type=\"add\" GUID=\"{guid}\" Path=\"/Values/X\">text<Item /></ModOp>\r\n"
            )
        };
        let text = format!(
            "<ModOps>\r\n{}{}{}{}</ModOps>\r\n",
            line("1"),
            op("9", "50"),
            line("2"),
            op("9", "50")
        );
        assert_eq!(join_alike(&text), text);
        assert_eq!(join_alike(&text).matches("<ModOp ").count(), 4);
    }

    #[test]
    fn a_guid_said_twice_is_left_alone() {
        let twice = "  <ModOp GUID=\"1\" GUID=\"2\" Type=\"remove\" Path=\"/Values/X\" />\r\n";
        let text = format!("<ModOps>\r\n{twice}{twice}</ModOps>\r\n");
        assert_eq!(join_alike(&text), text);
    }

    /// Nothing the port writes may put a blank into a GUID list: the game's
    /// loader splits at commas without trimming, so `"1, 2"` would target `" 2"`
    /// and miss. Joined lists contain only the plain GUIDs of the operations.
    #[test]
    fn joined_guid_lists_contain_no_blanks() {
        let text = format!(
            "<ModOps>\r\n{}{}{}</ModOps>",
            op("1", "50"),
            op("2", "50"),
            op("3", "50")
        );
        let joined = join_alike(&text);
        assert!(joined.contains("GUID=\"1,2,3\""), "{joined}");
        assert!(
            !joined.contains("1, 2") && !joined.contains("2, 3"),
            "{joined}"
        );
        assert!(!joined.contains(" 2") && !joined.contains(" 3"), "{joined}");
        for line in joined.lines().filter(|line| line.contains("GUID=\"")) {
            let Some(start) = line.find("GUID=\"") else {
                continue;
            };
            let value = &line[start + 6..];
            let Some(end) = value.find('"') else {
                continue;
            };
            let list = &value[..end];
            for token in list.split(',') {
                assert!(
                    !token.is_empty() && token.bytes().all(|byte| byte.is_ascii_digit()),
                    "GUID list {list:?} has a blank or non-digit token: {line}"
                );
            }
        }
    }

    #[test]
    fn what_is_no_plain_operation_is_left_alone() {
        let asset = "  <ModOp GUID=\"191388\" Type=\"addNextSibling\">\r\n    <Asset>\r\n      <!-- note -->\r\n    </Asset>\r\n  </ModOp>\r\n";
        let text = format!("<ModOps>\r\n{asset}{asset}  <Group />\r\n</ModOps>\r\n");
        assert_eq!(join_alike(&text), text);
        assert_eq!(join_alike(""), "");
    }
}
