//! Rust source read just deep enough to find names, numbers and string
//! literals with what stands around them. Comments are left out; nothing is
//! checked, so text that is no Rust gives tokens all the same.

/// What a token is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum T {
    Ident,
    /// A string literal of any kind: `".."`, `r".."`, `r#".."#`, `b".."`.
    Str,
    Num,
    /// One sign, or one of the signs of two characters in `TWO`.
    Punct,
    /// `'a`, `'static`.
    Life,
    /// `'a'`, `b'a'`.
    Char,
}

#[derive(Clone, Copy, Debug)]
pub struct Tok {
    pub k: T,
    /// The line it starts in, counted from 1.
    pub line: u32,
    /// Where it stands in the text: bytes `[a, b)`.
    pub a: u32,
    pub b: u32,
}

/// The signs of two characters that are one token.
const TWO: &[&str] = &[
    "=>", "==", "!=", "::", "->", "..", "&&", "||", "<=", ">=", "+=", "-=", "*=", "/=", "|=", "&=",
];

/// `u32::MAX`: no such token.
pub const NONE: u32 = u32::MAX;

/// One file as tokens.
pub struct Lexed<'a> {
    pub text: &'a str,
    pub toks: Vec<Tok>,
    /// For each token the `(`, `[` or `{` around it; `NONE` outside all.
    pub parent: Vec<u32>,
    /// For an opening bracket its closing one, and the other way round;
    /// `NONE` for every other token and for a bracket without a partner.
    pub pair: Vec<u32>,
    /// The token stands in an item under `#[cfg(test)]`.
    pub test: Vec<bool>,
    /// The names of `#[cfg(test)] mod NAME;` lines: files of tests.
    pub test_mods: Vec<String>,
}

fn is_ident_start(c: u8) -> bool {
    c.is_ascii_alphabetic() || c == b'_' || c >= 0x80
}

fn is_ident(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c >= 0x80
}

impl<'a> Lexed<'a> {
    pub fn new(text: &'a str) -> Lexed<'a> {
        let b = text.as_bytes();
        let n = b.len();
        let mut toks: Vec<Tok> = Vec::new();
        let mut line = 1u32;
        let mut i = 0usize;
        // Counts the line ends in `[from, to)`.
        let lines_in = |from: usize, to: usize, line: &mut u32| {
            *line += b[from..to].iter().filter(|&&c| c == b'\n').count() as u32;
        };
        while i < n {
            let c = b[i];
            if c == b'\n' {
                lines_in(i, i + 1, &mut line);
                i += 1;
                continue;
            }
            if c.is_ascii_whitespace() {
                i += 1;
                continue;
            }
            // Comments.
            if c == b'/' && i + 1 < n && b[i + 1] == b'/' {
                while i < n && b[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            if c == b'/' && i + 1 < n && b[i + 1] == b'*' {
                let from = i;
                let mut depth = 1;
                i += 2;
                while i < n && depth > 0 {
                    if b[i] == b'/' && i + 1 < n && b[i + 1] == b'*' {
                        depth += 1;
                        i += 2;
                    } else if b[i] == b'*' && i + 1 < n && b[i + 1] == b'/' {
                        depth -= 1;
                        i += 2;
                    } else {
                        i += 1;
                    }
                }
                lines_in(from, i, &mut line);
                continue;
            }
            let start = i;
            let at_line = line;
            // Strings: plain, raw, byte.
            let mut j = i;
            if c == b'b' && j + 1 < n && (b[j + 1] == b'"' || b[j + 1] == b'r' || b[j + 1] == b'\'')
            {
                j += 1;
            }
            if j < n && b[j] == b'r' {
                let mut k = j + 1;
                while k < n && b[k] == b'#' {
                    k += 1;
                }
                let hashes = k - (j + 1);
                if k < n && b[k] == b'"' {
                    // A raw string ends at `"` with as many `#` as it began.
                    let mut e = k + 1;
                    while e < n {
                        if b[e] == b'"'
                            && e + 1 + hashes <= n
                            && b[e + 1..e + 1 + hashes].iter().all(|&h| h == b'#')
                        {
                            e += 1 + hashes;
                            break;
                        }
                        e += 1;
                    }
                    lines_in(start, e.min(n), &mut line);
                    i = e.min(n);
                    toks.push(Tok {
                        k: T::Str,
                        line: at_line,
                        a: start as u32,
                        b: i as u32,
                    });
                    continue;
                }
            }
            if j < n && b[j] == b'"' && (j == i || b[i] == b'b') {
                let mut e = j + 1;
                while e < n && b[e] != b'"' {
                    if b[e] == b'\\' {
                        e += 1;
                    }
                    e += 1;
                }
                let e = (e + 1).min(n);
                lines_in(start, e, &mut line);
                i = e;
                toks.push(Tok {
                    k: T::Str,
                    line: at_line,
                    a: start as u32,
                    b: i as u32,
                });
                continue;
            }
            // A character, or a lifetime.
            if j < n && b[j] == b'\'' && (j == i || b[i] == b'b') {
                let q = j;
                let lit_end = if q + 1 < n && b[q + 1] == b'\\' {
                    let mut e = q + 2;
                    // The sign after the backslash, then on to the quote.
                    e += 1;
                    while e < n && b[e] != b'\'' && b[e] != b'\n' {
                        e += 1;
                    }
                    (e < n && b[e] == b'\'').then_some(e + 1)
                } else if q + 1 < n {
                    // One character of any width, then the quote.
                    let w = text[q + 1..].chars().next().map_or(1, char::len_utf8);
                    (q + 1 + w < n && b[q + 1 + w] == b'\'' && b[q + 1] != b'\'')
                        .then_some(q + 2 + w)
                } else {
                    None
                };
                if let Some(e) = lit_end {
                    i = e;
                    toks.push(Tok {
                        k: T::Char,
                        line: at_line,
                        a: start as u32,
                        b: i as u32,
                    });
                    continue;
                }
                if j == i {
                    let mut e = q + 1;
                    while e < n && is_ident(b[e]) {
                        e += 1;
                    }
                    i = e.max(q + 1);
                    toks.push(Tok {
                        k: T::Life,
                        line: at_line,
                        a: start as u32,
                        b: i as u32,
                    });
                    continue;
                }
            }
            if is_ident_start(c) {
                let mut e = i + 1;
                // `r#name`
                if c == b'r' && e + 1 < n && b[e] == b'#' && is_ident_start(b[e + 1]) {
                    e += 1;
                }
                while e < n && is_ident(b[e]) {
                    e += 1;
                }
                i = e;
                toks.push(Tok {
                    k: T::Ident,
                    line: at_line,
                    a: start as u32,
                    b: i as u32,
                });
                continue;
            }
            if c.is_ascii_digit() {
                let mut e = i + 1;
                while e < n
                    && (is_ident(b[e]) || (b[e] == b'.' && e + 1 < n && b[e + 1].is_ascii_digit()))
                {
                    e += 1;
                }
                i = e;
                toks.push(Tok {
                    k: T::Num,
                    line: at_line,
                    a: start as u32,
                    b: i as u32,
                });
                continue;
            }
            let len = if i + 1 < n && TWO.iter().any(|t| t.as_bytes() == &b[i..i + 2]) {
                2
            } else {
                text[i..].chars().next().map_or(1, char::len_utf8)
            };
            i += len;
            toks.push(Tok {
                k: T::Punct,
                line: at_line,
                a: start as u32,
                b: i as u32,
            });
        }
        let mut lx = Lexed {
            text,
            toks,
            parent: Vec::new(),
            pair: Vec::new(),
            test: Vec::new(),
            test_mods: Vec::new(),
        };
        lx.brackets();
        lx.tests();
        lx
    }

    /// The text of a token.
    pub fn t(&self, i: usize) -> &'a str {
        match self.toks.get(i) {
            Some(t) => &self.text[t.a as usize..t.b as usize],
            None => "",
        }
    }

    pub fn is(&self, i: usize, k: T, text: &str) -> bool {
        self.toks.get(i).is_some_and(|t| t.k == k) && self.t(i) == text
    }

    pub fn is_punct(&self, i: usize, text: &str) -> bool {
        self.is(i, T::Punct, text)
    }

    pub fn is_ident(&self, i: usize, text: &str) -> bool {
        self.is(i, T::Ident, text)
    }

    /// What a string literal holds: escapes read, quotes off.
    pub fn str_val(&self, i: usize) -> String {
        let raw = self.t(i);
        let raw = raw.strip_prefix('b').unwrap_or(raw);
        if let Some(r) = raw.strip_prefix('r') {
            let body = r.trim_matches('#');
            return body
                .strip_prefix('"')
                .and_then(|s| s.strip_suffix('"'))
                .unwrap_or(body)
                .to_string();
        }
        let body = raw
            .strip_prefix('"')
            .map(|s| s.strip_suffix('"').unwrap_or(s))
            .unwrap_or(raw);
        let mut out = String::with_capacity(body.len());
        let mut it = body.chars().peekable();
        while let Some(c) = it.next() {
            if c != '\\' {
                out.push(c);
                continue;
            }
            match it.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some('0') => out.push('\0'),
                Some('x') => {
                    let hex: String = it.by_ref().take(2).collect();
                    if let Some(c) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                        out.push(c);
                    }
                }
                Some('u') => {
                    let mut hex = String::new();
                    if it.peek() == Some(&'{') {
                        it.next();
                        for h in it.by_ref() {
                            if h == '}' {
                                break;
                            }
                            hex.push(h);
                        }
                    }
                    if let Some(c) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                        out.push(c);
                    }
                }
                // A backslash at the end of a line: the line goes on after
                // the blanks of the next one.
                Some('\n') => {
                    while it.peek().is_some_and(|c| c.is_whitespace()) {
                        it.next();
                    }
                }
                Some('\r') => {
                    while it.peek().is_some_and(|c| c.is_whitespace()) {
                        it.next();
                    }
                }
                Some(other) => out.push(other),
                None => {}
            }
        }
        out
    }

    /// The number a token holds, when it is a whole number: `12`, `1_000`,
    /// `0x1F`, `7u32`.
    pub fn num_val(&self, i: usize) -> Option<i64> {
        if self.toks.get(i)?.k != T::Num {
            return None;
        }
        let raw: String = self.t(i).chars().filter(|&c| c != '_').collect();
        if let Some(hex) = raw.strip_prefix("0x") {
            let digits: String = hex.chars().take_while(char::is_ascii_hexdigit).collect();
            return i64::from_str_radix(&digits, 16).ok();
        }
        if raw.contains('.') {
            return None;
        }
        let digits: String = raw.chars().take_while(char::is_ascii_digit).collect();
        digits.parse().ok()
    }

    fn brackets(&mut self) {
        let n = self.toks.len();
        self.parent = vec![NONE; n];
        self.pair = vec![NONE; n];
        let mut stack: Vec<u32> = Vec::new();
        for i in 0..n {
            self.parent[i] = stack.last().copied().unwrap_or(NONE);
            if self.toks[i].k != T::Punct {
                continue;
            }
            match self.t(i) {
                "(" | "[" | "{" => stack.push(i as u32),
                ")" | "]" | "}" => {
                    let want = match self.t(i) {
                        ")" => "(",
                        "]" => "[",
                        _ => "{",
                    };
                    // A closing bracket belongs to the nearest opening one
                    // of its kind; what was opened in between is dropped.
                    if let Some(k) = stack.iter().rposition(|&o| self.t(o as usize) == want) {
                        let o = stack[k];
                        stack.truncate(k);
                        self.pair[o as usize] = i as u32;
                        self.pair[i] = o;
                        self.parent[i] = stack.last().copied().unwrap_or(NONE);
                    }
                }
                _ => {}
            }
        }
    }

    /// The token after the last one of the item that starts at `i`: after
    /// its `;`, or after the `}` of its body.
    fn item_end(&self, i: usize) -> usize {
        let n = self.toks.len();
        let mut k = i;
        while k < n {
            if self.toks[k].k == T::Punct {
                match self.t(k) {
                    ";" => return k + 1,
                    "{" => {
                        return match self.pair[k] {
                            NONE => n,
                            c => c as usize + 1,
                        };
                    }
                    "(" | "[" => {
                        if self.pair[k] != NONE {
                            k = self.pair[k] as usize;
                        }
                    }
                    // The end of what is around the item.
                    ")" | "]" | "}" => return k,
                    _ => {}
                }
            }
            k += 1;
        }
        n
    }

    /// Marks what stands under `#[cfg(test)]`.
    fn tests(&mut self) {
        let n = self.toks.len();
        self.test = vec![false; n];
        let mut i = 0;
        while i + 6 < n {
            let is_cfg_test = self.is_punct(i, "#")
                && self.is_punct(i + 1, "[")
                && self.is_ident(i + 2, "cfg")
                && self.is_punct(i + 3, "(")
                && self.is_ident(i + 4, "test")
                && self.is_punct(i + 5, ")")
                && self.is_punct(i + 6, "]");
            if !is_cfg_test {
                i += 1;
                continue;
            }
            // More attributes may follow before the item.
            let mut k = i + 7;
            while self.is_punct(k, "#") && self.is_punct(k + 1, "[") && self.pair[k + 1] != NONE {
                k = self.pair[k + 1] as usize + 1;
            }
            let end = self.item_end(k);
            // `mod NAME;` after `pub`, `pub(crate)`.
            let mut m = k;
            if self.is_ident(m, "pub") {
                m += 1;
                if self.is_punct(m, "(") && self.pair[m] != NONE {
                    m = self.pair[m] as usize + 1;
                }
            }
            if self.is_ident(m, "mod")
                && self.toks.get(m + 1).is_some_and(|t| t.k == T::Ident)
                && self.is_punct(m + 2, ";")
            {
                self.test_mods.push(self.t(m + 1).to_string());
            }
            for flag in &mut self.test[i..end.min(n)] {
                *flag = true;
            }
            i = end.max(i + 7);
        }
    }

    /// The fields of the struct literal whose `{` is the token `open`, as
    /// (name, first token of the value, token after the value), in order.
    /// Fields of literals inside it are not among them.
    pub fn fields(&self, open: usize) -> Vec<(&'a str, usize, usize)> {
        let mut out = Vec::new();
        let close = match self.pair.get(open) {
            Some(&c) if c != NONE => c as usize,
            _ => return out,
        };
        let mut i = open + 1;
        while i < close {
            // name : value ,
            if self.toks[i].k == T::Ident && self.is_punct(i + 1, ":") {
                let from = i + 2;
                let mut k = from;
                while k < close && !self.is_punct(k, ",") {
                    if self.pair[k] != NONE && (self.pair[k] as usize) > k {
                        k = self.pair[k] as usize;
                    }
                    k += 1;
                }
                out.push((self.t(i), from, k.min(close)));
                i = k + 1;
            } else {
                // Something else (`..base`, a shorthand field): on to the comma.
                let mut k = i;
                while k < close && !self.is_punct(k, ",") {
                    if self.pair[k] != NONE && (self.pair[k] as usize) > k {
                        k = self.pair[k] as usize;
                    }
                    k += 1;
                }
                i = k + 1;
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(text: &str) -> Vec<(T, String)> {
        let lx = Lexed::new(text);
        (0..lx.toks.len())
            .map(|i| (lx.toks[i].k, lx.t(i).to_string()))
            .collect()
    }

    #[test]
    fn strings_characters_lifetimes_and_comments() {
        let text = r##"// "no string" 12345
let a = "one // no comment"; /* gone "x" /* nested */ still gone */
let b = r#"raw "quoted" text"#; let c = b"bytes";
fn f<'a>(x: &'a str) -> char { if x == "\"q\"" { '\'' } else { 'x' } }
let d = '"'; let e = "after";
"##;
        let got = kinds(text);
        let strs: Vec<&str> = got
            .iter()
            .filter(|(k, _)| *k == T::Str)
            .map(|(_, s)| s.as_str())
            .collect();
        assert_eq!(
            strs,
            [
                "\"one // no comment\"",
                "r#\"raw \"quoted\" text\"#",
                "b\"bytes\"",
                "\"\\\"q\\\"\"",
                "\"after\""
            ]
        );
        let lives: Vec<&str> = got
            .iter()
            .filter(|(k, _)| *k == T::Life)
            .map(|(_, s)| s.as_str())
            .collect();
        assert_eq!(lives, ["'a", "'a"]);
        let chars: Vec<&str> = got
            .iter()
            .filter(|(k, _)| *k == T::Char)
            .map(|(_, s)| s.as_str())
            .collect();
        assert_eq!(chars, ["'\\''", "'x'", "'\"'"]);
        // Nothing of the comments is a token.
        assert!(
            !got.iter()
                .any(|(_, s)| s == "12345" || s == "gone" || s == "nested")
        );
        let lx = Lexed::new(text);
        let at = |s: &str| (0..lx.toks.len()).find(|&i| lx.t(i) == s).unwrap();
        assert_eq!(
            lx.str_val(at("r#\"raw \"quoted\" text\"#")),
            "raw \"quoted\" text"
        );
        assert_eq!(lx.str_val(at("\"\\\"q\\\"\"")), "\"q\"");
        assert_eq!(lx.toks[at("\"after\"")].line, 5);
    }

    #[test]
    fn signs_numbers_and_escapes() {
        let got = kinds("a => b == c != d::e |x| f || g 1_000 0x1F 1..2 t.0 2.5");
        let texts: Vec<&str> = got.iter().map(|(_, s)| s.as_str()).collect();
        assert_eq!(
            texts,
            [
                "a", "=>", "b", "==", "c", "!=", "d", "::", "e", "|", "x", "|", "f", "||", "g",
                "1_000", "0x1F", "1", "..", "2", "t", ".", "0", "2.5"
            ]
        );
        let lx = Lexed::new("\"a\\tb\\u{41}\\x42\\\n   c\" 1_000 0x1F 2.5 7u32");
        assert_eq!(lx.str_val(0), "a\tbABc");
        assert_eq!(lx.num_val(1), Some(1000));
        assert_eq!(lx.num_val(2), Some(31));
        assert_eq!(lx.num_val(3), None);
        assert_eq!(lx.num_val(4), Some(7));
    }

    #[test]
    fn brackets_fields_and_test_code() {
        let text = r#"const ROWS: &[Spec] = &[
    Spec { line: 120, name: "a", inner: Rect { x: 1, line: 999 }, lines: &[7, 8] },
];
#[cfg(test)]
mod tests;
#[cfg(test)]
#[allow(dead_code)]
mod checks {
    const T: &str = "in a test";
}
#[cfg(test)]
use std::fmt;
fn real() -> &'static str { "real" }
"#;
        let lx = Lexed::new(text);
        let at = |s: &str| (0..lx.toks.len()).find(|&i| lx.t(i) == s).unwrap();
        // The first `Spec` is the type in `&[Spec]`; the literal is the next.
        let lit = (0..lx.toks.len())
            .find(|&i| lx.is_ident(i, "Spec") && lx.is_punct(i + 1, "{"))
            .unwrap();
        let fields = lx.fields(lit + 1);
        let names: Vec<&str> = fields.iter().map(|f| f.0).collect();
        // `x` and the second `line` belong to the literal inside.
        assert_eq!(names, ["line", "name", "inner", "lines"]);
        assert_eq!(lx.num_val(fields[0].1), Some(120));
        assert_eq!(lx.str_val(fields[1].1), "a");
        // The value of `lines` runs to its comma: `& [ 7 , 8 ]`.
        assert_eq!(fields[3].2 - fields[3].1, 6);
        assert_eq!(lx.test_mods, ["tests"]);
        assert!(lx.test[at("\"in a test\"")]);
        assert!(lx.test[at("fmt")]);
        assert!(!lx.test[at("\"real\"")]);
        assert!(!lx.test[at("ROWS")]);
        // Brackets know their partner and what is around them.
        let brace = lit + 1;
        assert_eq!(lx.t(lx.pair[brace] as usize), "}");
        assert_eq!(lx.parent[at("name")], brace as u32);
    }
}
