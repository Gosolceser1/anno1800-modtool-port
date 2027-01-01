//! The port's side: Rust sources, their comments, and the line numbers of
//! the original that the comments cite.

use std::fs;
use std::path::Path;

use crate::au3::Index;
use crate::rust::{Lexed, T};

pub struct SrcFile {
    /// Path from the root, with `/`.
    pub rel: String,
    pub text: String,
}

fn walk(dir: &Path, rel: &str, ext: &str, skip: &[&str], out: &mut Vec<SrcFile>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = rd.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let name = e.file_name().to_string_lossy().to_string();
        let path = e.path();
        let rel = format!("{rel}/{name}");
        if path.is_dir() {
            if !skip.contains(&name.as_str()) {
                walk(&path, &rel, ext, skip, out);
            }
        } else if name.ends_with(ext)
            && let Ok(bytes) = fs::read(&path)
        {
            out.push(SrcFile {
                rel,
                text: String::from_utf8_lossy(&bytes).into_owned(),
            });
        }
    }
}

/// Every `.rs` under `crates/`, without `crates/viewer`, build output, and
/// this tool itself (its tests hold made-up citations).
pub fn load_rs(root: &Path) -> Vec<SrcFile> {
    let mut out = Vec::new();
    let skip = ["viewer", "target", "modtool-research"];
    walk(&root.join("crates"), "crates", ".rs", &skip, &mut out);
    out
}

/// Every `.md` under `docs/`, `DIFFERENCES.md` first.
pub fn load_docs(root: &Path) -> Vec<SrcFile> {
    let mut out = Vec::new();
    walk(&root.join("docs"), "docs", ".md", &[], &mut out);
    out.sort_by_key(|f| (!f.rel.ends_with("/DIFFERENCES.md"), f.rel.clone()));
    out
}

/// The comment text of each line that has one: `//`, `///`, `//!` and
/// `/* */`. Strings (also raw and many-line ones) are not comments.
pub fn comments(text: &str) -> Vec<(u32, &str)> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut line = 1u32;
    let mut i = 0;
    let ident = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    while i < b.len() {
        match b[i] {
            b'\n' => {
                line += 1;
                i += 1;
            }
            b'/' if b.get(i + 1) == Some(&b'/') => {
                let end = b[i..]
                    .iter()
                    .position(|&c| c == b'\n')
                    .map_or(b.len(), |p| i + p);
                // `///` and `//!` are comments too: their third sign is no text.
                let from = if matches!(b.get(i + 2), Some(b'/' | b'!')) {
                    i + 3
                } else {
                    i + 2
                };
                out.push((line, text[from..end].trim_end_matches('\r')));
                i = end;
            }
            b'/' if b.get(i + 1) == Some(&b'*') => {
                let mut depth = 1;
                let mut from = i + 2;
                i += 2;
                while i < b.len() && depth > 0 {
                    if b[i] == b'\n' {
                        out.push((line, text[from..i].trim_end_matches('\r')));
                        line += 1;
                        from = i + 1;
                        i += 1;
                    } else if b[i] == b'*' && b.get(i + 1) == Some(&b'/') {
                        depth -= 1;
                        if depth == 0 {
                            out.push((line, &text[from..i]));
                        }
                        i += 2;
                    } else if b[i] == b'/' && b.get(i + 1) == Some(&b'*') {
                        depth += 1;
                        i += 2;
                    } else {
                        i += 1;
                    }
                }
            }
            b'"' => {
                i += 1;
                while i < b.len() && b[i] != b'"' {
                    if b[i] == b'\\' {
                        i += 1;
                    }
                    if b.get(i) == Some(&b'\n') {
                        line += 1;
                    }
                    i += 1;
                }
                i += 1;
            }
            b'r' if (i == 0 || !ident(b[i - 1]) || b[i - 1] == b'b')
                && matches!(b.get(i + 1), Some(b'"' | b'#')) =>
            {
                let mut j = i + 1;
                while b.get(j) == Some(&b'#') {
                    j += 1;
                }
                if b.get(j) != Some(&b'"') {
                    i += 1;
                    continue;
                }
                let hashes = j - i - 1;
                i = j + 1;
                loop {
                    match b.get(i) {
                        None => break,
                        Some(b'\n') => line += 1,
                        Some(b'"')
                            if b.len() >= i + 1 + hashes
                                && b[i + 1..i + 1 + hashes].iter().all(|&c| c == b'#') =>
                        {
                            i += 1 + hashes;
                            break;
                        }
                        _ => {}
                    }
                    i += 1;
                }
            }
            b'\'' => {
                // A character, or a lifetime that has no closing quote.
                if b.get(i + 1) == Some(&b'\\') {
                    i += 2;
                    while i < b.len() && b[i] != b'\'' && b[i] != b'\n' {
                        i += 1;
                    }
                    i += 1;
                } else {
                    let width = match b.get(i + 1) {
                        Some(&c) if c >= 0xF0 => 4,
                        Some(&c) if c >= 0xE0 => 3,
                        Some(&c) if c >= 0xC0 => 2,
                        _ => 1,
                    };
                    if b.get(i + 1 + width) == Some(&b'\'') {
                        i += width + 2;
                    } else {
                        i += 1;
                    }
                }
            }
            _ => i += 1,
        }
    }
    out
}

/// A citation as it stands in a comment.
#[derive(Debug, PartialEq, Eq, Clone)]
pub struct RawCite {
    pub a: u32,
    pub b: u32,
    pub range: bool,
    /// The word in capitals right before the number: maybe the function
    /// the lines are said to be of.
    pub anchor: Option<String>,
    /// Every word in capitals of the clause before the number, nearest
    /// first: maybe function names.
    pub names: Vec<String>,
}

/// Words before a five-digit number that make it something else than a line
/// of the original.
const NOT_LINES: &[&str] = &[
    "guid", "guids", "id", "ids", "menu", "chain", "building", "asset", "assets", "item",
    "product", "pool", "text", "icon", "template", "port", "pid", "code", "error", "size", "value",
    "amount", "count", "about", "over", "than",
];

/// Words after a five-digit number that make it an amount.
const UNITS: &[&str] = &[
    "bytes", "ms", "px", "kb", "files", "lines", "assets", "rows", "items",
];

/// Words that may stand between a function name and its line numbers.
const FILLER: &[&str] = &[
    "source", "sources", "line", "lines", "at", "original", "autoit", "au3", "and", "see", "from",
    "in", "around", "near", "l", "ll", "calls", "call", "to",
];

fn is_word(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c == b'$'
}

fn is_caps_name(w: &str) -> bool {
    let letters = w.bytes().filter(u8::is_ascii_uppercase).count();
    w.len() >= 3
        && letters >= 2
        && !w.as_bytes()[0].is_ascii_digit()
        && w.bytes()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_')
}

/// Steps back over one word before `end`. Returns the word and where it
/// starts; `None` at the start of the text or at the end of a sentence
/// (a semicolon, or a full stop before a blank).
fn word_back(text: &str, mut end: usize) -> Option<(&str, usize)> {
    let b = text.as_bytes();
    while end > 0 && !is_word(b[end - 1]) {
        end -= 1;
        if b[end] == b';' || (b[end] == b'.' && b.get(end + 1) == Some(&b' ')) {
            return None;
        }
    }
    if end == 0 {
        return None;
    }
    let mut start = end;
    while start > 0 && is_word(b[start - 1]) {
        start -= 1;
    }
    Some((&text[start..end], start))
}

fn is_line_number(w: &str) -> bool {
    w.len() == 5 && w.bytes().all(|c| c.is_ascii_digit())
}

/// The word in capitals that stands right before the number at `pos`:
/// only punctuation, filler words (`source`, `lines`, `at` ...) and short
/// numbers may stand between. `` `CREATEMOD` (source 53064) `` gives
/// `CREATEMOD`; after another line number there is none.
fn anchor_before(text: &str, pos: usize) -> Option<String> {
    let mut end = pos;
    for _ in 0..8 {
        let (w, start) = word_back(text, end)?;
        end = start;
        let short_number = w.bytes().all(|c| c.is_ascii_digit()) && !is_line_number(w);
        if short_number || FILLER.contains(&w.to_ascii_lowercase().as_str()) {
            continue;
        }
        return is_caps_name(w).then(|| w.to_string());
    }
    None
}

/// Every word in capitals of the clause the number at `pos` closes: back
/// to the line number before it, or to the end of the sentence before.
/// The nearest comes first.
fn names_before(text: &str, pos: usize) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let mut end = pos;
    while let Some((w, start)) = word_back(text, end) {
        end = start;
        if is_line_number(w) {
            break;
        }
        if is_caps_name(w) && !names.iter().any(|n| n == w) {
            names.push(w.to_string());
        }
    }
    names
}

/// The word just before `pos`, in small letters, and the sign before `pos`.
/// A colon between them is stepped over: `GUID: 54533` gives `guid`.
fn word_before(text: &str, pos: usize) -> (String, u8) {
    let b = text.as_bytes();
    let mut end = pos;
    while end > 0 && b[end - 1] == b' ' {
        end -= 1;
    }
    let sign = if end > 0 { b[end - 1] } else { b' ' };
    if sign == b':' {
        end -= 1;
        while end > 0 && b[end - 1] == b' ' {
            end -= 1;
        }
    }
    let mut start = end;
    while start > 0 && b[start - 1].is_ascii_alphabetic() {
        start -= 1;
    }
    (text[start..end].to_ascii_lowercase(), sign)
}

/// Is the number at `pos` the next one of a list written with slashes,
/// `44150/44170` or `71950 / 72446`?
fn after_slash_of_a_number(b: &[u8], pos: usize) -> bool {
    let mut end = pos;
    while end > 0 && b[end - 1] == b' ' {
        end -= 1;
    }
    if end == 0 || b[end - 1] != b'/' {
        return false;
    }
    end -= 1;
    while end > 0 && b[end - 1] == b' ' {
        end -= 1;
    }
    end >= 5 && digits_at(b, end - 5, 5).is_some()
}

/// A run of exactly `len` digits that starts at `i` and is a number of its
/// own (no letter, digit, or decimal point touching it).
fn digits_at(b: &[u8], i: usize, len: usize) -> Option<u32> {
    if i + len > b.len() || !b[i..i + len].iter().all(u8::is_ascii_digit) {
        return None;
    }
    if i > 0 && (is_word(b[i - 1]) || (b[i - 1] == b'.' && i > 1 && b[i - 2].is_ascii_digit())) {
        return None;
    }
    match b.get(i + len) {
        Some(&c) if is_word(c) => return None,
        Some(b'.') if b.get(i + len + 1).is_some_and(u8::is_ascii_digit) => return None,
        _ => {}
    }
    std::str::from_utf8(&b[i..i + len]).ok()?.parse().ok()
}

/// A five-digit number of a comment: a citation, or the reason why not.
pub struct Found {
    pub cite: RawCite,
    pub skipped: Option<&'static str>,
}

/// Looks at every five-digit number of one comment line.
///
/// * In the original's own code (`own_from..=last`) a number is a citation,
///   unless the words around it show a value: `GUID 54533`, `id=54533`,
///   `54533 bytes`.
/// * Elsewhere (the libraries before `own_from`, or past the end) a number
///   is a citation only when a function of the original is named before it;
///   most such numbers are GUIDs.
///
/// A range `A-B` counts when one of its ends does.
pub fn scan(comment: &str, own_from: u32, last: u32, is_func: &dyn Fn(&str) -> bool) -> Vec<Found> {
    let b = comment.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if !b[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let run = b[i..].iter().take_while(|c| c.is_ascii_digit()).count();
        let Some(a) = (run == 5).then(|| digits_at(b, i, 5)).flatten() else {
            i += run;
            continue;
        };
        let start = i;
        i += 5;
        // A range: a dash (also the long ones) or `..`, then five digits.
        let mut j = i;
        while b.get(j) == Some(&b' ') {
            j += 1;
        }
        let rest = &comment[j..];
        let dash = ["-", "\u{2013}", "\u{2014}", "\u{2012}", ".."]
            .iter()
            .find(|d| rest.starts_with(**d))
            .map(|d| d.len());
        let mut second = None;
        if let Some(d) = dash {
            let mut k = j + d;
            while b.get(k) == Some(&b' ') {
                k += 1;
            }
            if let Some(v) = digits_at(b, k, 5) {
                second = Some(v);
                i = k + 5;
            }
        }
        let names = names_before(comment, start);
        let anchor = anchor_before(comment, start);
        let named = anchor.as_deref().is_some_and(is_func);
        let own = |n: u32| (own_from..=last).contains(&n);
        let in_own = own(a) || second.is_some_and(own);
        if !in_own && !named {
            // Not in the own code and no function named: no citation. It
            // gets a line in the list of skipped numbers only when it could
            // be a line of the libraries; the others are plainly values.
            if a < own_from && second.is_none_or(|s| s < own_from) {
                out.push(Found {
                    cite: RawCite {
                        a,
                        b: second.unwrap_or(a),
                        range: second.is_some(),
                        anchor,
                        names,
                    },
                    skipped: Some("below the own code and no function named before it"),
                });
            }
            continue;
        }
        let mut skipped = None;
        if second.is_none() {
            let (word, sign) = word_before(comment, start);
            let next = comment[start + 5..].trim_start();
            if NOT_LINES.contains(&word.as_str()) {
                skipped = Some("the word before it names a value");
            } else if matches!(
                sign,
                b'#' | b'=' | b'"' | b'\'' | b'\\' | b'+' | b'-' | b'<' | b'>'
            ) || (sign == b'/' && !after_slash_of_a_number(b, start))
            {
                skipped = Some("the sign before it makes it a value");
            } else if next.starts_with('"')
                || next.starts_with('%')
                || UNITS.iter().any(|u| {
                    next.strip_prefix(u)
                        .is_some_and(|r| !r.starts_with(|c: char| c.is_ascii_alphanumeric()))
                })
            {
                skipped = Some("what follows it makes it an amount");
            }
        }
        out.push(Found {
            cite: RawCite {
                a,
                b: second.unwrap_or(a),
                range: second.is_some(),
                anchor,
                names,
            },
            skipped,
        });
    }
    out
}

/// The citations of one comment line; see [`scan`].
#[cfg(test)]
pub fn extract(
    comment: &str,
    own_from: u32,
    last: u32,
    is_func: &dyn Fn(&str) -> bool,
) -> Vec<RawCite> {
    scan(comment, own_from, last, is_func)
        .into_iter()
        .filter(|f| f.skipped.is_none())
        .map(|f| f.cite)
        .collect()
}

/// A citation with where it stands in the port and what is wrong with it.
pub struct Cite {
    pub file: u32,
    pub line: u32,
    pub raw: RawCite,
    pub problems: Vec<String>,
}

impl Cite {
    /// Does it point at usable lines (in the file, not reversed, not huge)?
    pub fn usable(&self, ix: &Index) -> bool {
        self.raw.a <= self.raw.b && self.raw.b <= ix.last_line() && self.raw.b - self.raw.a <= 3000
    }
    pub fn label(&self) -> String {
        if self.raw.range {
            format!("{}-{}", self.raw.a, self.raw.b)
        } else {
            self.raw.a.to_string()
        }
    }
}

/// What is wrong with one citation; empty when nothing is.
pub fn check(ix: &Index, c: &RawCite) -> Vec<String> {
    let mut p = Vec::new();
    let last = ix.last_line();
    if c.a > c.b {
        p.push("reversed".to_string());
        return p;
    }
    if c.b > last {
        p.push(format!("outside the original (lines 1-{last})"));
        return p;
    }
    if c.b - c.a > 3000 {
        p.push(format!("longer than 3000 lines ({})", c.b - c.a + 1));
        return p;
    }
    // The functions the comment names in the clause of this citation.
    let named: Vec<&crate::au3::Func> = c
        .names
        .iter()
        .filter_map(|n| ix.find_func(n))
        .map(|f| &ix.funcs[f as usize])
        .collect();
    let (fa, fb) = (ix.func_at(c.a), ix.func_at(c.b));
    if let (Some(x), Some(y)) = (fa, fb)
        && x != y
    {
        let (x, y) = (&ix.funcs[x as usize], &ix.funcs[y as usize]);
        let both = named.iter().any(|f| f.name == x.name) && named.iter().any(|f| f.name == y.name);
        p.push(format!(
            "starts in {} and ends in {}{}",
            x.name,
            y.name,
            if both {
                " (the comment names both)"
            } else {
                ""
            }
        ));
    }
    // A named function fits when the lines lie in it, or when one of the
    // lines holds its name (the comment points at a call of it). Lines at
    // the top level are in no function: globals, which any function uses.
    let fits = |f: &&crate::au3::Func| {
        (c.a <= f.end && c.b >= f.start)
            || (c.a..=c.b).any(|l| crate::has_word_ci(&ix.lines[l as usize], &f.name))
    };
    let top_level = fa.is_none() && fb.is_none();
    if let Some(f) = named.first()
        && !top_level
        && !named.iter().any(fits)
    {
        p.push(format!(
            "names {} ({}-{}) but the lines are in {}",
            f.name,
            f.start,
            f.end,
            ix.func_name_at(c.a)
        ));
    }
    p
}

/// A number that was not taken as a citation, and why.
pub struct Skipped {
    pub file: u32,
    pub line: u32,
    pub number: u32,
    pub why: &'static str,
}

/// Every citation in the given sources, checked, and the numbers left out.
pub fn all_cites(ix: &Index, files: &[SrcFile]) -> (Vec<Cite>, Vec<Skipped>) {
    let mut out = Vec::new();
    let mut left = Vec::new();
    let is_func = |n: &str| ix.find_func(n).is_some();
    for (fi, f) in files.iter().enumerate() {
        for (line, text) in comments(&f.text) {
            for found in scan(text, ix.own_from, ix.last_line(), &is_func) {
                match found.skipped {
                    Some(why) => left.push(Skipped {
                        file: fi as u32,
                        line,
                        number: found.cite.a,
                        why,
                    }),
                    None => {
                        let problems = check(ix, &found.cite);
                        out.push(Cite {
                            file: fi as u32,
                            line,
                            raw: found.cite,
                            problems,
                        });
                    }
                }
            }
        }
    }
    (out, left)
}

// ------------------------------------------------ line numbers in data

/// Is the file one of tests: under a `tests` or `benches` folder, or one of
/// the names the port gives its test helpers?
pub fn is_test_file(rel: &str) -> bool {
    rel.contains("/tests/")
        || rel.contains("/benches/")
        || ["/tests.rs", "/testing.rs", "/test_drive.rs"]
            .iter()
            .any(|e| rel.ends_with(e))
}

/// One struct literal of the port that stands for something the original
/// makes at a known line: a row of the tables under `tables/`,
///
/// ```text
/// ControlSpec { instance: "I0017", line: 61523, function: "CREATEVEHICLEGUI",
///     kind: Kind::Label, var: "$LBAPPTITLE", text_en: "..", .. }
/// ```
///
/// or such a literal anywhere else. Its line numbers stand in data, where
/// no comment cites them.
#[derive(Debug, Default, Clone)]
pub struct Row {
    pub file: u32,
    /// The line of the Rust file the literal starts in.
    pub at: u32,
    /// The type of the literal: `ControlSpec`.
    pub ty: String,
    /// `line:` or `source_line:` - the line of the original that makes the
    /// thing - and the line of the Rust file the number stands in.
    pub line: Option<(u32, u32)>,
    /// `init_lines: &[..]`: lines of the original that set it up, each with
    /// the line of the Rust file.
    pub init: Vec<(u32, u32)>,
    /// `function:`, `var:`, `instance:`; `text_en:` or `title:`; the last
    /// word of `kind:`. Empty when the literal has no such field or the
    /// field is no plain text.
    pub function: String,
    /// The line of the Rust file the `function:` field stands in; 0 when
    /// there is none.
    pub function_at: u32,
    pub var: String,
    pub instance: String,
    pub text: String,
    pub kind: String,
    /// It stands in test code.
    pub test: bool,
}

impl Row {
    /// Every line of the original the row names, each with the line of the
    /// Rust file it stands in.
    pub fn lines(&self) -> impl Iterator<Item = (u32, u32)> + '_ {
        self.line.into_iter().chain(self.init.iter().copied())
    }

    /// "ControlSpec $BTSAVE Button \"Save\"".
    pub fn label(&self) -> String {
        let mut s = self.ty.clone();
        for part in [&self.var, &self.kind] {
            if !part.is_empty() {
                s.push(' ');
                s.push_str(part);
            }
        }
        if !self.text.is_empty() {
            s.push_str(&format!(" \"{}\"", crate::clip(&self.text, 40)));
        }
        s
    }
}

/// The rows of the given sources: every struct literal with a `line:` or
/// `source_line:` number, or with a `var:` text that names a variable of
/// the original.
pub fn rows(files: &[SrcFile]) -> Vec<Row> {
    let mut out = Vec::new();
    for (fi, f) in files.iter().enumerate() {
        // Only a file that can hold such a literal is read token by token.
        if !f.text.contains("line:") && !f.text.contains("var:") {
            continue;
        }
        let lx = Lexed::new(&f.text);
        let test_file = is_test_file(&f.rel);
        for i in 0..lx.toks.len() {
            // A type name and `{`: a literal, or a pattern of that type.
            if lx.toks[i].k != T::Ident
                || !lx.is_punct(i + 1, "{")
                || !lx.t(i).as_bytes()[0].is_ascii_uppercase()
            {
                continue;
            }
            let mut row = Row {
                file: fi as u32,
                at: lx.toks[i].line,
                ty: lx.t(i).to_string(),
                test: test_file || lx.test[i],
                ..Row::default()
            };
            for (name, a, b) in lx.fields(i + 1) {
                let number = |k: usize| {
                    lx.num_val(k)
                        .filter(|&n| n > 0 && n <= i64::from(u32::MAX))
                        .map(|n| (n as u32, lx.toks[k].line))
                };
                let text = || (b == a + 1 && lx.toks[a].k == T::Str).then(|| lx.str_val(a));
                match name {
                    "line" | "source_line" if b == a + 1 => row.line = number(a).or(row.line),
                    "init_lines" => row.init.extend((a..b).filter_map(number)),
                    "function" => {
                        row.function = text().unwrap_or_default();
                        row.function_at = lx.toks[a].line;
                    }
                    "var" => row.var = text().unwrap_or_default(),
                    "instance" => row.instance = text().unwrap_or_default(),
                    "text_en" | "title" => {
                        if let Some(t) = text().filter(|t| !t.is_empty()) {
                            row.text = t;
                        }
                    }
                    "kind" => {
                        if let Some(k) = (a..b).rev().find(|&k| lx.toks[k].k == T::Ident) {
                            row.kind = lx.t(k).to_string();
                        }
                    }
                    _ => {}
                }
            }
            if row.line.is_some() || row.var.starts_with('$') {
                out.push(row);
            }
        }
    }
    out
}

/// What is wrong with the lines a row names; `None` when nothing is. The
/// row says which function makes the thing: its `line` must lie in that
/// function. The lines that set the thing up later (`init_lines`) may
/// stand anywhere in the original.
pub fn row_problem(ix: &Index, r: &Row) -> Option<String> {
    let last = ix.last_line();
    let named = (!r.function.is_empty()).then(|| ix.find_func(&r.function));
    if let Some(None) = named {
        return Some(format!(
            "names {}, which is no function of the original",
            r.function
        ));
    }
    if let Some((n, _)) = r.lines().find(|(n, _)| *n > last) {
        return Some(format!("line {n} is outside the original (1-{last})"));
    }
    if let (Some((n, _)), Some(Some(f))) = (r.line, named) {
        let f = &ix.funcs[f as usize];
        if n < f.start || n > f.end {
            return Some(format!(
                "line {n} is in {}, the row says {} ({}-{})",
                ix.func_name_at(n),
                f.name,
                f.start,
                f.end
            ));
        }
    }
    None
}

/// Does a row's line count as a citation of the original? In the program's
/// own code it does; below it (library code, where most numbers of that
/// size are something else) only when the row names the function the line
/// lies in.
pub fn row_line_counts(ix: &Index, r: &Row, n: u32) -> bool {
    if n > ix.last_line() {
        return false;
    }
    n >= ix.own_from
        || ix
            .find_func(&r.function)
            .is_some_and(|f| ix.func_at(n) == Some(f))
}

// ------------------------------------------------------------- by name

/// A place of the port that holds the name of a function of the original
/// in capitals, in a comment or in a text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Named {
    pub func: u32,
    pub file: u32,
    pub line: u32,
    /// In a comment; otherwise in a string literal.
    pub comment: bool,
}

/// The words in capitals of a text that are names in `known`: where each
/// starts and what it stands for. A word after `$` is a variable, not a
/// function.
fn caps_words<'a>(
    text: &'a str,
    known: &'a std::collections::HashMap<&str, u32>,
) -> impl Iterator<Item = (usize, u32)> + 'a {
    let b = text.as_bytes();
    let mut i = 0;
    std::iter::from_fn(move || {
        while i < b.len() {
            if !is_word(b[i]) {
                i += 1;
                continue;
            }
            let start = i;
            while i < b.len() && is_word(b[i]) {
                i += 1;
            }
            let w = &text[start..i];
            if w.len() >= 2
                && (b[start].is_ascii_uppercase() || b[start] == b'_')
                && let Some(&f) = known.get(w)
            {
                return Some((start, f));
            }
        }
        None
    })
}

/// Every place where a comment or a string literal of the given sources
/// holds the name of a function of the original, written in capitals as
/// the original writes it. One entry for each line and function.
pub fn named(ix: &Index, files: &[SrcFile]) -> Vec<Named> {
    let known: std::collections::HashMap<&str, u32> = ix
        .funcs
        .iter()
        .enumerate()
        .map(|(i, f)| (f.name.as_str(), i as u32))
        .collect();
    let mut out: Vec<Named> = Vec::new();
    for (fi, f) in files.iter().enumerate() {
        let from = out.len();
        for (line, text) in comments(&f.text) {
            for (_, func) in caps_words(text, &known) {
                out.push(Named {
                    func,
                    file: fi as u32,
                    line,
                    comment: true,
                });
            }
        }
        let lx = Lexed::new(&f.text);
        for t in lx.toks.iter().filter(|t| t.k == T::Str) {
            let raw = &f.text[t.a as usize..t.b as usize];
            for (at, func) in caps_words(raw, &known) {
                // In a text of several lines: the line of the word itself.
                let down = raw.as_bytes()[..at].iter().filter(|&&c| c == b'\n').count();
                out.push(Named {
                    func,
                    file: fi as u32,
                    line: t.line + down as u32,
                    comment: false,
                });
            }
        }
        // One entry for each line and function; a comment before a text.
        out[from..].sort_by_key(|n| (n.line, n.func, !n.comment));
        let mut seen: Option<(u32, u32)> = None;
        let mut k = from;
        for j in from..out.len() {
            let key = (out[j].line, out[j].func);
            if seen != Some(key) {
                out[k] = out[j];
                k += 1;
                seen = Some(key);
            }
        }
        out.truncate(k);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ex(s: &str) -> Vec<(u32, u32, bool, Option<&'static str>)> {
        let is_func = |n: &str| n.starts_with('_') || n == "FARFUNC";
        extract(s, 38000, 78572, &is_func)
            .into_iter()
            .map(|c| {
                let name: Option<&'static str> =
                    (!c.names.is_empty()).then(|| &*c.names.join("+").leak());
                (c.a, c.b, c.range, name)
            })
            .collect()
    }

    #[test]
    fn a_range_and_a_single_line() {
        assert_eq!(
            ex(" `OUTPUTBUILDMENU` (54533-54612)."),
            [(54533, 54612, true, Some("OUTPUTBUILDMENU"))]
        );
        assert_eq!(
            ex("/ `CREATEMOD` 53064"),
            [(53064, 53064, false, Some("CREATEMOD"))]
        );
        // The long dash, and the word "source" between name and lines.
        assert_eq!(
            ex("/ `CHECKALIENSESSIONS` (source 76808\u{2013}76831), action half"),
            [(76808, 76831, true, Some("CHECKALIENSESSIONS"))]
        );
        assert_eq!(ex(" 47590 - 47601"), [(47590, 47601, true, None)]);
    }

    #[test]
    fn two_functions_in_one_line() {
        assert_eq!(
            ex("! `MENUSUSING` 47590\u{2013}47623, `GETPRODCHAIN` 47548\u{2013}47589 |"),
            [
                (47590, 47623, true, Some("MENUSUSING")),
                (47548, 47589, true, Some("GETPRODCHAIN")),
            ]
        );
        assert_eq!(
            ex(" (`MENUSUSING` / `GETPRODCHAIN` 47590-47601, row built at 51020-51029)"),
            [
                (47590, 47601, true, Some("GETPRODCHAIN+MENUSUSING")),
                (51020, 51029, true, None),
            ]
        );
        assert_eq!(
            ex(" `LOADFARMXML` (50839) and `LOADFACTORYXML` (51291); quiet"),
            [
                (50839, 50839, false, Some("LOADFARMXML")),
                (51291, 51291, false, Some("LOADFACTORYXML")),
            ]
        );
        // A doc comment that starts with the number.
        assert_eq!(
            ex(" 65059 but never handled"),
            [(65059, 65059, false, None)]
        );
        // Lists with slashes and arrows are lists of citations.
        assert_eq!(
            ex(
                " 44150/44170: kept; 71950 / 72446 too; 56041 \u{2192} 56135\u{2013}56175 \u{2192} 56176"
            ),
            [
                (44150, 44150, false, None),
                (44170, 44170, false, None),
                (71950, 71950, false, None),
                (72446, 72446, false, None),
                (56041, 56041, false, None),
                (56135, 56175, true, None),
                (56176, 56176, false, None),
            ]
        );
        // Library lines (below the own code) count only after a function name.
        assert_eq!(
            ex(
                " `_XMLGETVALUE` (source 36293\u{2013}36326), `_STRINGSIZE` 37168, GUIDs 24792, 24793-24799"
            ),
            [
                (36293, 36326, true, Some("_XMLGETVALUE")),
                (37168, 37168, false, Some("_STRINGSIZE")),
            ]
        );
        // A quoted value stays a value, also after a function name.
        assert_eq!(ex(" `GUICtrlSetData($IDESC, _TEXTFORID(\"11143\"))`."), []);
        // A variable is not a function name.
        assert_eq!(
            ex("/ `$G_VERSION` (38452) in 5.5"),
            [(38452, 38452, false, None)]
        );
    }

    #[test]
    fn numbers_that_are_no_citations() {
        assert_eq!(ex(" GUID 54533 is the farm"), []);
        assert_eq!(ex(" Menu 59001 lists chain 41270"), []);
        assert_eq!(ex(" 1400000000 is the base, 180023 too, 1234 too"), []);
        assert_eq!(ex(" under the range: 12345, 37999 and 99999"), []);
        assert_eq!(ex(" factor 1.54533 and 54533.5 and v54533 and 0x54533"), []);
        assert_eq!(
            ex(" text 54533 \"Hello\", 54533% of it, 54533 lines long"),
            []
        );
        assert_eq!(ex(" GUID: 54533, guid=54533, #54533, a/54533"), []);
        assert_eq!(ex(" takes 54533 bytes, id=54533"), []);
    }

    #[test]
    fn comments_not_strings() {
        let src = "let a = \"// 54533 not a comment\"; // real 54533\n\
                   let b = r#\"multi\n// 54540 inside raw\n\"#; let c = '\"'; /* block 54550 */\n\
                   /// doc 54560\nfn f<'a>(x: &'a str) {} // tail 54570\n";
        let got: Vec<_> = comments(src)
            .into_iter()
            .map(|(l, t)| (l, t.trim().to_string()))
            .collect();
        assert_eq!(
            got,
            [
                (1, "real 54533".to_string()),
                (4, "block 54550".to_string()),
                (5, "doc 54560".to_string()),
                (6, "tail 54570".to_string()),
            ]
        );
    }

    fn sample() -> Index {
        let mut src = String::new();
        for n in 1..=40 {
            let line = match n {
                10 => "Func ONE()",
                12 => "TWO()",
                20 => "EndFunc",
                21 => "Func TWO()",
                30 => "EndFunc",
                _ => "$A = 1",
            };
            src.push_str(&format!("{:05}: {line}\n", 50000 + n));
        }
        let mut ix = Index::parse(&src);
        ix.own_from = 50001;
        ix
    }

    fn problems(s: &str) -> Vec<String> {
        let ix = sample();
        let is_func = |n: &str| ix.find_func(n).is_some();
        extract(s, 50001, 50040, &is_func)
            .iter()
            .flat_map(|c| check(&ix, c))
            .collect()
    }

    #[test]
    fn rows_of_the_data_and_names_in_comments_and_texts() {
        let ix = sample();
        let table = concat!(
            "pub struct ControlSpec { pub line: u32, pub var: &'static str }\n",
            "pub const ROWS: &[ControlSpec] = &[\n",
            "    ControlSpec { instance: \"I1\", line: 50012, function: \"ONE\", kind: Kind::Button, \
             var: \"$BTSAVE\", text_en: \"Save\", rect: Rect { x: 1, line: 50030 }, init_lines: &[] },\n",
            "    ControlSpec {\n",
            "        instance: \"I2\",\n",
            "        line: 50025, // not 50011\n",
            "        function: \"ONE\",\n",
            "        kind: Kind::Label,\n",
            "        var: form::NAME,\n",
            "        text_en: \"\",\n",
            "        init_lines: &[50013, 50022],\n",
            "    },\n",
            "];\n",
            "pub const WIN: WindowSpec = WindowSpec { title: \"Win\", function: \"TWO\", source_line: 50021 };\n",
            "const MENU: MenuSpec = MenuSpec { var: \"$MENU\", line: 50014, items: &[MenuItemSpec { var: \
             \"$M_ONE\", text_en: \"One\", line: 50015 }] };\n",
            "const PLAIN: Named = Named { var: \"$ONLYNAMED\" };\n",
            "const OTHER: Pos = Pos { line: 7, col: 2 };\n",
            "#[cfg(test)]\n",
            "const T: ControlSpec = ControlSpec { line: 1, function: \"TEST_X\", var: \"\" };\n",
        );
        let files = [SrcFile {
            rel: "crates/gui/src/tables/win.rs".to_string(),
            text: table.to_string(),
        }];
        let rows = rows(&files);
        let got: Vec<String> = rows
            .iter()
            .map(|r| {
                format!(
                    "{} {} {:?} {:?} {}{}",
                    r.at,
                    r.label(),
                    r.line,
                    r.init,
                    r.function,
                    if r.test { " test" } else { "" }
                )
            })
            .collect();
        assert_eq!(
            got,
            [
                // The field of the literal inside (`Rect`) is not the row's:
                // that literal is one of its own.
                "3 ControlSpec $BTSAVE Button \"Save\" Some((50012, 3)) [] ONE",
                "3 Rect Some((50030, 3)) [] ",
                // Many lines; a constant as `var` is no text; a number in a
                // comment is no field.
                "4 ControlSpec Label Some((50025, 6)) [(50013, 11), (50022, 11)] ONE",
                "14 WindowSpec \"Win\" Some((50021, 14)) [] TWO",
                "15 MenuSpec $MENU Some((50014, 15)) [] ",
                "15 MenuItemSpec $M_ONE \"One\" Some((50015, 15)) [] ",
                // A literal with a variable of the original and no line.
                "16 Named $ONLYNAMED None [] ",
                "17 Pos Some((7, 17)) [] ",
                "19 ControlSpec Some((1, 19)) [] TEST_X test",
            ]
        );
        let problems: Vec<Option<String>> = rows.iter().map(|r| row_problem(&ix, r)).collect();
        assert_eq!(problems[0], None);
        // Its `line` lies in TWO; the lines that set it up may stand anywhere.
        assert_eq!(
            problems[2].as_deref(),
            Some("line 50025 is in TWO, the row says ONE (50010-50020)")
        );
        assert_eq!(problems[3], None);
        assert_eq!(
            problems[8].as_deref(),
            Some("names TEST_X, which is no function of the original")
        );
        // A line of the own code counts; a number below it only in the
        // function the row names.
        let counts = |k: usize| {
            rows[k]
                .lines()
                .map(|(l, _)| row_line_counts(&ix, &rows[k], l))
                .collect::<Vec<_>>()
        };
        assert_eq!(counts(0), [true]);
        assert_eq!(counts(2), [true, true, true]);
        assert_eq!(counts(7), [false]);
        assert_eq!(counts(8), [false]);
        assert!(is_test_file("crates/gui/tests/a.rs"));
        assert!(is_test_file("crates/gui/src/editors/item/testing.rs"));
        assert!(!is_test_file("crates/gui/src/contests.rs"));

        // Names: in capitals, in a comment or a text; not after `$`, not
        // as a part of a longer word, not in the code itself.
        let text = concat!(
            "// as ONE does, and TWO; ONE again\n",
            "const ONE: &str = \"call of TWO\"; // not $ONE, not ONES, not one\n",
            "let s = \"a text\n of two lines with ONE\";\n",
        );
        let files = [SrcFile {
            rel: "crates/a/src/x.rs".to_string(),
            text: text.to_string(),
        }];
        let one = ix.find_func("ONE").unwrap();
        let two = ix.find_func("TWO").unwrap();
        let got: Vec<(u32, u32, bool)> = named(&ix, &files)
            .iter()
            .map(|n| (n.line, n.func, n.comment))
            .collect();
        assert_eq!(
            got,
            [
                (1, one, true),
                (1, two, true),
                (2, two, false),
                (4, one, false),
            ]
        );
    }

    #[test]
    fn checks() {
        assert_eq!(problems(" `ONE` (50010-50020)"), Vec::<String>::new());
        assert_eq!(problems(" `TWO` call at 50012"), Vec::<String>::new());
        assert_eq!(problems(" `TWO`/`ONE` 50010-50020"), Vec::<String>::new());
        // The lines of a call of the named function, also in a long range.
        assert_eq!(
            problems(" uses of `TWO` (50011-50019)"),
            Vec::<String>::new()
        );
        // A global that the named function uses.
        assert_eq!(problems(" limit of `ONE` (50003)"), Vec::<String>::new());
        // The name goes with the first number after it, not with the next.
        assert_eq!(problems(" `ONE` (50011, 50025)"), Vec::<String>::new());
        // Two functions in one clause: one of them fits.
        assert_eq!(
            problems(" `TWO` with the bar of `ONE` (50022)"),
            Vec::<String>::new()
        );
        assert_eq!(
            problems(" `ONE`/`TWO` (50015-50025)"),
            ["starts in ONE and ends in TWO (the comment names both)"]
        );
        assert_eq!(problems(" globals 50001-50005"), Vec::<String>::new());
        assert_eq!(
            problems(" (50015-50025)"),
            ["starts in ONE and ends in TWO"]
        );
        assert_eq!(problems(" (50025-50015)"), ["reversed"]);
        assert_eq!(
            problems(" `ONE` (50022-50028)"),
            ["names ONE (50010-50020) but the lines are in TWO"]
        );
        assert_eq!(
            problems(" (50030-50090)"),
            ["outside the original (lines 1-50040)"]
        );
        // Past the end: a citation only because a function is named.
        assert_eq!(
            problems(" `TWO` 50077"),
            ["outside the original (lines 1-50040)"]
        );
        assert_eq!(problems(" some 50077"), Vec::<String>::new());
    }
}
