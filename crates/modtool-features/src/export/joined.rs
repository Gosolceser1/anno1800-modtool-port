//! Operations that say the same for several objects become one with a list of GUIDs.
//!
//! The mod loader of Anno 1800 takes `GUID="1,2,3"` and does the operation for each of them, in
//! that order (proved on the real game file: `two_ways_of_writing_give_the_same_game` in
//! `modtool-modloader`). The original wrote one operation for each object, 56 alike for an item
//! in 56 reward pools.
//!
//! Only neighbours are joined: no operation, comment or other line lies between two joined
//! operations, and the loader runs the GUID list in the order it is written.  A sequence
//! `A(g1), X(g2), A(g2)` therefore stays three operations; joining the two `A` across `X`
//! would run `A(g2)` before `X(g2)` and change the game.
//!
//! A list never names an object twice: `A(g1), A(g1)` stays two operations.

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
            // An object is named once in a list: the same operation a second time for it
            // does its work a second time, and stays an operation of its own.
            (Some(op), Some((first, guids)))
                if op.opening == first.opening
                    && op.rest == first.rest
                    && !guids.contains(&op.guid) =>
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
    use std::fs;
    use std::time::{Duration, Instant};

    use super::join_alike;

    const ASSETS: &str = "data/config/export/main/asset/assets.xml";
    const GAME: &str = "<AssetList><Assets>\
<Asset><Template>Product</Template><Values><Standard><GUID>100</GUID><Name>One</Name></Standard><Count>0</Count></Values></Asset>\
<Asset><Template>Product</Template><Values><Standard><GUID>101</GUID><Name>Two</Name></Standard><Count>0</Count></Values></Asset>\
<Asset><Template>Product</Template><Values><Standard><GUID>102</GUID><Name>Three</Name></Standard><Count>0</Count></Values></Asset>\
<Asset><Template>Product</Template><Values><Standard><GUID>103</GUID><Name>Four</Name></Standard><Count>0</Count></Values></Asset>\
</Assets></AssetList>";

    /// The game's loader (`Which::Anno1800`: `installed_in` orders and applies for 1800) on
    /// the small game document above, with one mod folder on disk reused for every call.
    struct Engine {
        dir: tempfile::TempDir,
        list: std::path::PathBuf,
    }

    impl Engine {
        fn new() -> Self {
            let dir = tempfile::tempdir().expect("tempdir");
            let folder = dir.path().join("joined_test");
            let at = folder.join("data/config/export/main/asset");
            fs::create_dir_all(&at).unwrap();
            fs::write(
                folder.join("modinfo.json"),
                r#"{"ModID":"joined_test","Version":"1.0.0"}"#,
            )
            .unwrap();
            let list = at.join("assets.xml");
            Self { dir, list }
        }

        fn applied_all(&self, mod_ops: &str) -> modtool_modloader::applied::Applied {
            fs::write(&self.list, mod_ops).unwrap();
            let installed = modtool_modloader::applied::installed_in(self.dir.path()).unwrap();
            assert!(installed.mods.len() == 1);
            installed.applied(ASSETS, GAME.as_bytes()).unwrap()
        }

        fn applied(&self, mod_ops: &str) -> Vec<u8> {
            let result = self.applied_all(mod_ops);
            for (title, told) in &result.told {
                assert!(
                    told.problems.is_empty(),
                    "{title}: {:?}\n{mod_ops}",
                    told.problems
                );
            }
            result.bytes
        }
    }

    fn name_of(applied: &[u8], guid: &str) -> String {
        let document =
            modtool_core::asset_xml::Document::parse_bytes(applied).expect("parse applied game");
        let asset = document
            .descendants_named(document.root(), "Asset")
            .find(|asset| {
                document
                    .path_text(*asset, &["Values", "Standard", "GUID"])
                    .is_some_and(|value| value.trim() == guid)
            })
            .expect("asset");
        document
            .path_text(asset, &["Values", "Standard", "Name"])
            .unwrap_or_default()
            .trim()
            .to_owned()
    }

    fn replace_name(guid: &str, value: &str) -> String {
        format!(
            "  <ModOp GUID=\"{guid}\" Type=\"replace\" Path=\"/Values/Standard/Name\">\r\n    <Name>{value}</Name>\r\n  </ModOp>\r\n"
        )
    }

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
    /// The same operation twice for the same object does its work twice (an item twice in
    /// one pool). A list never names an object twice, so nothing rests on what a loader
    /// does with `GUID="7,7"`.
    #[test]
    fn the_same_operation_twice_for_one_object_stays_two() {
        let twice = format!("<ModOps>\r\n{}{}</ModOps>\r\n", op("7", "5"), op("7", "5"));
        assert_eq!(join_alike(&twice), twice);
        let mixed = format!(
            "<ModOps>\r\n{}{}{}{}</ModOps>\r\n",
            op("7", "5"),
            op("8", "5"),
            op("7", "5"),
            op("9", "5")
        );
        let joined = join_alike(&mixed);
        assert_eq!(joined.matches("<ModOp ").count(), 2, "{joined}");
        assert!(joined.contains("GUID=\"7,8\"") && joined.contains("GUID=\"7,9\""));
    }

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

    /// `A(g1), X(g2), A(g2)`: joining the two `A` across `X` would run `A(g2)` before `X(g2)`.
    /// Only neighbours are joined, so the engine gives the same game bytes, and the naive
    /// order really differs.
    #[test]
    fn alike_operations_around_another_stay_in_order_in_the_engine() {
        let unjoined = format!(
            "<ModOps>\r\n{}{}{}</ModOps>\r\n",
            replace_name("100", "A"),
            replace_name("102", "X"),
            replace_name("102", "A")
        );
        let joined = join_alike(&unjoined);
        assert_eq!(joined, unjoined, "A(g1), X(g2), A(g2) must not join");
        assert_eq!(joined.matches("<ModOp ").count(), 3);
        let engine = Engine::new();
        let from_unjoined = engine.applied(&unjoined);
        let from_joined = engine.applied(&joined);
        assert_eq!(from_joined, from_unjoined);
        assert_eq!(name_of(&from_joined, "102"), "A");
        assert_eq!(name_of(&from_joined, "100"), "A");

        let naive = format!(
            "<ModOps>\r\n  <ModOp GUID=\"100,102\" Type=\"replace\" Path=\"/Values/Standard/Name\">\r\n    <Name>A</Name>\r\n  </ModOp>\r\n{}</ModOps>\r\n",
            replace_name("102", "X"),
        );
        let naive_bytes = engine.applied(&naive);
        assert_ne!(
            naive_bytes, from_unjoined,
            "the naive join would give a different game"
        );
        assert_eq!(name_of(&naive_bytes, "102"), "X");
    }

    /// Some hundred random sequences over four objects: the engine gives the same bytes for
    /// the joined and the unjoined text, and the whole test stays under ten seconds.
    #[test]
    fn random_sequences_give_the_same_game_joined_and_unjoined() {
        let started = Instant::now();
        let engine = Engine::new();
        let mut state: u64 = 0x4D59_5DF4_D0F3_3173;
        let mut next = || {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (state >> 33) as u32
        };
        let mut joined_cases = 0usize;
        for case in 0..100 {
            let length = 1 + (next() % 12) as usize;
            let mut ops = String::new();
            for _ in 0..length {
                let guid = 100 + (next() % 4);
                let value = next() % 4;
                match next() % 5 {
                    0 | 1 => ops.push_str(&replace_name(&guid.to_string(), &format!("n{value}"))),
                    2 => ops.push_str(&format!(
                        "  <ModOp GUID=\"{guid}\" Type=\"replace\" Path=\"/Values/Count\">\r\n    <Count>{value}</Count>\r\n  </ModOp>\r\n"
                    )),
                    3 => ops.push_str(&format!(
                        "  <ModOp GUID=\"{guid}\" Type=\"add\" Path=\"/Values\">\r\n    <Extra>{value}</Extra>\r\n  </ModOp>\r\n"
                    )),
                    _ => ops.push_str(&format!(
                        "  <ModOp GUID=\"{guid}\" Type=\"remove\" Path=\"/Values/Count\" />\r\n"
                    )),
                }
            }
            let unjoined = format!("<ModOps>\r\n{ops}</ModOps>\r\n");
            let joined = join_alike(&unjoined);
            assert!(
                modtool_mods::ModOpsDocument::parse(&joined)
                    .unwrap()
                    .is_valid(),
                "case {case}: joined text is not valid:\n{joined}"
            );
            let from_unjoined = engine.applied_all(&unjoined);
            let from_joined = engine.applied_all(&joined);
            assert_eq!(
                from_joined.bytes, from_unjoined.bytes,
                "case {case}: joined game differs:\nunjoined:\n{unjoined}\njoined:\n{joined}"
            );
            let counts = |result: &modtool_modloader::applied::Applied| {
                result
                    .told
                    .iter()
                    .map(|(_, told)| (told.made, told.unmet, told.touched.clone()))
                    .collect::<Vec<_>>()
            };
            assert_eq!(
                counts(&from_joined),
                counts(&from_unjoined),
                "case {case}: joined result counts differ"
            );
            if joined != unjoined {
                joined_cases += 1;
            }
        }
        let elapsed = started.elapsed();
        eprintln!(
            "random sequences: 100 cases, {joined_cases} joined, {:.2?}",
            elapsed
        );
        assert!(joined_cases > 10, "too few joined cases: {joined_cases}");
        assert!(
            elapsed < Duration::from_secs(10),
            "property test took {elapsed:.2?}"
        );
    }
}
