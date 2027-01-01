//! The commands. Each writes plain text into `out`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use crate::au3::{
    CallKind, Decl, Func, Index, K, Stmt, VarRef, enum_line, is_gui_create, item_end, show_number,
    signed_number, skip_index, text_of, writes_of,
};
use crate::flow::{ByRefDoes, Facts, HandOver, ParamWrite, block_effect};
use crate::modops::{self, ModOpRow, Trouble, kind_of};
use crate::port::{self, SrcFile};
use crate::{Ctx, clip, find_ci, has_word_ci};

pub fn need_func<'a>(cx: &'a Ctx, name: &str, out: &mut String) -> Option<(u32, &'a Func)> {
    if let Some(f) = cx.ix.find_func(name) {
        return Some((f, &cx.ix.funcs[f as usize]));
    }
    w!(out, "no function `{name}` in the original.");
    let key = name.trim().to_ascii_uppercase();
    let near: Vec<&str> = cx
        .ix
        .funcs
        .iter()
        .filter(|f| f.name.contains(&key))
        .map(|f| f.name.as_str())
        .take(15)
        .collect();
    if !near.is_empty() {
        w!(out, "names holding it: {}", near.join(", "));
    }
    None
}

/// "1 line", "7 lines".
pub fn count(n: usize, word: &str) -> String {
    if n == 1 {
        format!("1 {word}")
    } else {
        format!("{n} {word}s")
    }
}

pub fn lines_list(lines: &[u32], max: usize) -> String {
    let mut s: Vec<String> = lines.iter().take(max).map(u32::to_string).collect();
    if lines.len() > max {
        s.push(format!("+{} more", lines.len() - max));
    }
    s.join(" ")
}

pub fn more(out: &mut String, shown: usize, total: usize) {
    if total > shown {
        w!(
            out,
            "  ... {} more (--max {total} shows all)",
            total - shown
        );
    }
}

// ---------------------------------------------------------------- about

/// Lines of the given files that hold `word` as a whole word.
fn mentions<'a>(files: &'a [SrcFile], word: &str) -> Vec<(u32, u32, &'a str)> {
    let mut hits = Vec::new();
    for (fi, f) in files.iter().enumerate() {
        if find_ci(&f.text, word).is_none() {
            continue;
        }
        for (n, l) in f.text.lines().enumerate() {
            if has_word_ci(l, word) {
                hits.push((fi as u32, n as u32 + 1, l));
            }
        }
    }
    hits
}

fn print_hits(out: &mut String, files: &[SrcFile], hits: &[(u32, u32, &str)], max: usize) {
    for (fi, line, text) in hits.iter().take(max) {
        w!(
            out,
            "  {}:{line}: {}",
            files[*fi as usize].rel,
            clip(text, 110)
        );
    }
    more(out, max.min(hits.len()), hits.len());
}

/// What a GUI creation call says: its text, place and size.
fn gui_summary(ix: &Index, st: &Stmt) -> String {
    let Some(at) = (0..st.toks.len()).find(|&i| {
        st.toks[i].k == K::Ident
            && st.is_op(i + 1, "(")
            && (is_gui_create(&st.t(i).to_ascii_uppercase()) || ix.maker(st.t(i)).is_some())
    }) else {
        return String::new();
    };
    let name = st.t(at).to_ascii_uppercase();
    let a = Index::call_args(st, at);
    let g = |i: usize| a.get(i).map_or("?", String::as_str);
    if ix.func_by_name.contains_key(&name) {
        // A function of the file: what it gives back, when that is known.
        let makes = ix
            .maker(st.t(at))
            .map_or(String::new(), |m| format!("  [gives back a {}]", m.kind));
        format!("{}({}){makes}", st.t(at), clip(&a.join(", "), 90))
    } else if name == "GUICREATE" {
        format!(
            "{} title={} size={}x{} pos={},{}",
            st.t(at),
            g(0),
            g(1),
            g(2),
            g(3),
            g(4)
        )
    } else if name.starts_with('_') {
        format!("{}({})", st.t(at), clip(&a.join(", "), 90))
    } else if ["TAB", "PROGRESS", "SLIDER", "GRAPHIC"]
        .iter()
        .any(|k| name.ends_with(k))
    {
        format!("{} pos={},{} size={}x{}", st.t(at), g(0), g(1), g(2), g(3))
    } else if a.len() < 3 {
        format!("{} text={}", st.t(at), clip(g(0), 70))
    } else {
        let text = clip(g(0), 70);
        format!(
            "{} text={text} pos={},{} size={}x{}",
            st.t(at),
            g(1),
            g(2),
            g(3),
            g(4)
        )
    }
}

pub fn about(cx: &Ctx, word: &str, no_names: bool, out: &mut String) {
    let ix = &cx.ix;
    let word = word.trim();
    if !word.is_empty() && word.bytes().all(|c| c.is_ascii_digit()) {
        return about_line(cx, word.parse().unwrap_or(0), out);
    }
    let name = word.trim_start_matches('$').trim_end_matches("()");
    // Lines of the original that stand for the name: the port may cite them.
    let mut ranges: Vec<(u32, u32)> = Vec::new();
    let mut known = false;

    if let Some(fi) = ix.find_func(name) {
        known = true;
        let f = &ix.funcs[fi as usize];
        ranges.push((f.start, f.end));
        let own = if ix.is_own(fi) { "" } else { "  (library)" };
        w!(
            out,
            "FUNCTION {}  {}-{}  {} lines{own}",
            f.name,
            f.start,
            f.end,
            f.len()
        );
        w!(
            out,
            "  parameters: {}",
            if f.params.is_empty() {
                "none"
            } else {
                &f.params
            }
        );
        w!(
            out,
            "  callers: {} (`callers {}`)",
            caller_counts(ix, fi),
            f.name
        );
        let mut callees: Vec<&str> = Vec::new();
        for c in ix
            .calls
            .iter()
            .filter(|c| c.caller == Some(fi) && ix.is_own(c.callee))
        {
            let n = ix.funcs[c.callee as usize].name.as_str();
            if !callees.contains(&n) {
                callees.push(n);
            }
        }
        let total = callees.len();
        callees.truncate(24);
        let tail = if total > 24 {
            format!(" ... +{}", total - 24)
        } else {
            String::new()
        };
        w!(out, "  callees ({total} own): {}{tail}", callees.join(" "));
    }

    if let Some(v) = ix.find_var(name)
        && ix.globals.contains(&v)
    {
        known = true;
        let refs = refs_of(ix, v);
        let t = tally(ix, cx.facts(), v, &refs);
        w!(out, "GLOBAL ${}", ix.var_names[v as usize]);
        for d in t.decls.iter().take(4) {
            ranges.push((*d, *d));
        }
        kind_lines(ix, &t, out);
        w!(
            out,
            "  written: {}; read: {} in {} (`global {}`)",
            writers_line(ix, &t),
            count(t.reader_lines(), "line"),
            count(t.readers.len(), "place"),
            ix.var_names[v as usize]
        );
    } else if let Some(v) = ix.find_var(name) {
        known = true;
        let uses = ix.refs.iter().filter(|r| r.var == v).count();
        let fs: BTreeSet<_> = ix
            .refs
            .iter()
            .filter(|r| r.var == v)
            .map(|r| r.func)
            .collect();
        let names: Vec<&str> = fs
            .iter()
            .take(6)
            .map(|f| f.map_or("<top level>", |f| &ix.funcs[f as usize].name))
            .collect();
        w!(
            out,
            "LOCAL VARIABLE ${} (no global of that name)  {uses} uses in {} functions: {}",
            ix.var_names[v as usize],
            fs.len(),
            names.join(" ")
        );
    }
    // A variable that holds a window or a control: where it is created.
    if let Some(v) = ix.find_var(name) {
        let made: Vec<_> = ix.gui.iter().filter(|(g, _)| *g == v).collect();
        if !made.is_empty() {
            w!(
                out,
                "GUI CONTROL ${}  created {} times",
                ix.var_names[v as usize],
                made.len()
            );
            for (_, si) in made.iter().take(6) {
                let st = &ix.stmts[*si as usize];
                ranges.push((st.line, st.line));
                w!(
                    out,
                    "  {} in {}: {}",
                    st.line,
                    ix.func_name_at(st.line),
                    gui_summary(ix, st)
                );
            }
            more(out, 6.min(made.len()), made.len());
        }
    }
    if !known {
        w!(
            out,
            "`{name}` is no function and no global of the original."
        );
    }

    let lits: Vec<_> = ix
        .strings
        .iter()
        .filter(|s| find_ci(&s.text, name).is_some())
        .collect();
    w!(
        out,
        "STRINGS in the original holding `{name}`: {}",
        lits.len()
    );
    let max = cx.max.unwrap_or(10);
    for s in lits.iter().take(max) {
        w!(
            out,
            "  {} {}: \"{}\"",
            s.line,
            ix.func_name_at(s.line),
            clip(&s.text, 100)
        );
    }
    more(out, max.min(lits.len()), lits.len());

    if cx.root.is_none() {
        w!(out, "PORT: not found (give --root)");
        return;
    }
    let rs = cx.rs();
    let func = ix.find_func(name);
    let var = ix
        .find_var(name)
        .map(|v| format!("${}", ix.var_names[v as usize]));
    let in_ranges = |l: u32| ranges.iter().any(|(a, b)| *a <= l && l <= *b);
    // What points at it: line numbers in comments, rows of the port's data.
    let mut pointing: BTreeSet<(u32, u32)> = BTreeSet::new();
    let mut citing = 0;
    for c in cx.cites() {
        if c.usable(ix) && ranges.iter().any(|(a, b)| c.raw.a <= *b && c.raw.b >= *a) {
            citing += 1;
            pointing.insert((c.file, c.line));
        }
    }
    let mut rows = 0;
    for r in cx.rows() {
        let by_line = r
            .lines()
            .find(|(l, _)| in_ranges(*l) && port::row_line_counts(ix, r, *l));
        if by_line.is_some() || var.as_deref() == Some(r.var.as_str()) {
            rows += 1;
            pointing.insert((r.file, by_line.map_or(r.at, |(_, at)| at)));
        }
    }
    // What only names it. The port writes a name of the original as the
    // original does, in capitals: the same letters in small or mixed case
    // are plain words (`log.status(..)` is not STATUS, `&gt;` is not GT).
    let loose = mentions(rs, name);
    let mut naming: BTreeSet<(u32, u32)> = BTreeSet::new();
    if let Some(fi) = func {
        naming.extend(
            cx.named()
                .iter()
                .filter(|n| n.func == fi)
                .map(|n| (n.file, n.line)),
        );
    }
    if let Some(v) = &var {
        naming.extend(mentions_exact(rs, v).iter().map(|h| (h.0, h.1)));
    }
    if !known {
        naming.extend(loose.iter().map(|h| (h.0, h.1)));
    }
    naming.retain(|p| !pointing.contains(p));
    let other = loose
        .iter()
        .filter(|h| !pointing.contains(&(h.0, h.1)) && !naming.contains(&(h.0, h.1)))
        .count();
    let into = if ranges.is_empty() {
        String::new()
    } else {
        format!(
            " into {}",
            ranges
                .iter()
                .map(|(a, b)| if a == b {
                    a.to_string()
                } else {
                    format!("{a}-{b}")
                })
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    if !known {
        w!(
            out,
            "PORT: {} the word, in any case",
            verb(naming.len(), "Rust line holds", "Rust lines hold")
        );
    } else {
        let mut head = format!(
            "PORT: {}{into}, {}",
            verb(citing, "citation points", "citations point"),
            verb(
                rows,
                "row of the port's data names it",
                "rows of the port's data name it"
            )
        );
        if !no_names {
            let _ = write!(
                head,
                "; ~{} it without a line number",
                verb(naming.len(), "more line names", "more lines name")
            );
        }
        w!(out, "{head}");
    }
    let mut hits: Vec<(u32, u32, bool)> = pointing.iter().map(|p| (p.0, p.1, false)).collect();
    if !no_names || !known {
        hits.extend(naming.iter().map(|p| (p.0, p.1, known)));
    }
    hits.sort();
    let max = cx.max.unwrap_or(15);
    for (f, l, weak) in hits.iter().take(max) {
        let file = &rs[*f as usize];
        let text = file.text.lines().nth(*l as usize - 1).unwrap_or("");
        let mark = if *weak { "~ " } else { "" };
        w!(out, "  {mark}{}:{l}: {}", file.rel, clip(text, 110));
    }
    more(out, max.min(hits.len()), hits.len());
    if known && !no_names && !naming.is_empty() {
        if func.is_some() {
            w!(
                out,
                "  ~ = by name only: the name as the original writes it, in a comment or a text, \
                 with no line number of it in that line. Weak; `--no-names` leaves it out."
            );
        } else {
            w!(
                out,
                "  ~ = the line holds the variable's name with its `$`, as the original writes \
                 it, and no line number of it. `--no-names` leaves these out."
            );
        }
    }
    if other > 0 {
        w!(
            out,
            "  not counted: {} the word in small or mixed letters, or in the code itself - a \
             plain word there, mostly (`where {name}` lists them)",
            verb(other, "more line holds", "more lines hold")
        );
    }

    let docs = cx.docs();
    let dh = if known {
        let mut v = Vec::new();
        if let Some(fi) = func {
            v.extend(mentions_exact(docs, &ix.funcs[fi as usize].name));
        }
        if let Some(var) = &var {
            v.extend(mentions_exact(docs, var));
        }
        v.sort_by_key(|h| (h.0, h.1));
        v.dedup_by_key(|h| (h.0, h.1));
        v
    } else {
        mentions(docs, name)
    };
    // Lines of the docs that give a line number of it without its name.
    let mut citing: Vec<(u32, u32, (u32, u32), &str)> = Vec::new();
    if known && !ranges.is_empty() {
        for (fi, f) in docs.iter().enumerate() {
            for (k, l) in f.text.lines().enumerate() {
                let here = (fi as u32, k as u32 + 1);
                if !l.bytes().any(|c| c.is_ascii_digit()) || dh.iter().any(|h| (h.0, h.1) == here) {
                    continue;
                }
                if let Some(found) = port::scan(l, 1, ix.last_line(), &|_| true)
                    .into_iter()
                    .find(|f| {
                        let c = &f.cite;
                        f.skipped.is_none()
                            && c.a <= c.b
                            && c.b - c.a <= 3000
                            && ranges.iter().any(|(a, b)| c.a <= *b && c.b >= *a)
                    })
                {
                    citing.push((here.0, here.1, (found.cite.a, found.cite.b), l));
                }
            }
        }
    }
    if known {
        w!(
            out,
            "DOCS: {} the name as the original writes it, {} a line number of it without the name",
            verb(dh.len(), "line holds", "lines hold"),
            verb(citing.len(), "more gives", "more give")
        );
    } else {
        w!(out, "DOCS: {}", count(dh.len(), "line"));
    }
    let max = cx.max.unwrap_or(10);
    print_hits(out, docs, &dh, max);
    for (fi, line, (a, b), text) in citing.iter().take(max) {
        let label = if a == b {
            a.to_string()
        } else {
            format!("{a}-{b}")
        };
        w!(
            out,
            "  {}:{line}: [{label}] {}",
            docs[*fi as usize].rel,
            clip(text, 100)
        );
    }
    more(out, max.min(citing.len()), citing.len());
}

/// Lines of the given files that hold `word` exactly as it is written, as
/// a whole word: `STATUS` not in `log.status(`, not in `$STATUS`, not in
/// `STATUSBAR`. For a variable give the `$` with it.
fn mentions_exact<'a>(files: &'a [SrcFile], word: &str) -> Vec<(u32, u32, &'a str)> {
    let id = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let mut hits = Vec::new();
    if word.is_empty() || !word.is_ascii() {
        return hits;
    }
    for (fi, f) in files.iter().enumerate() {
        if !f.text.contains(word) {
            continue;
        }
        for (n, l) in f.text.lines().enumerate() {
            let b = l.as_bytes();
            let mut from = 0;
            while let Some(p) = l.get(from..).and_then(|rest| rest.find(word)) {
                let (s, e) = (from + p, from + p + word.len());
                let before = s == 0 || !(id(b[s - 1]) || b[s - 1] == b'$');
                let after = e == b.len() || !id(b[e]);
                if before && after {
                    hits.push((fi as u32, n as u32 + 1, l));
                    break;
                }
                from = s + 1;
            }
        }
    }
    hits
}

fn about_line(cx: &Ctx, n: u32, out: &mut String) {
    let ix = &cx.ix;
    if n == 0 || n > ix.last_line() {
        w!(
            out,
            "line {n} is outside the original (1-{}).",
            ix.last_line()
        );
        return;
    }
    match ix.func_at(n) {
        Some(f) => {
            let f = &ix.funcs[f as usize];
            w!(
                out,
                "LINE {n} is in {}  {}-{}  ({} lines)",
                f.name,
                f.start,
                f.end,
                f.len()
            );
        }
        None => {
            w!(out, "LINE {n} is at the top level (in no function)");
        }
    }
    for l in n.saturating_sub(2).max(1)..=(n + 2).min(ix.last_line()) {
        let mark = if l == n { ">" } else { " " };
        w!(out, " {mark}{l}: {}", clip(&ix.lines[l as usize], 150));
    }
    if cx.root.is_none() {
        return;
    }
    let rs = cx.rs();
    let mut hits: Vec<_> = cx
        .cites()
        .iter()
        .filter(|c| c.usable(ix) && c.raw.a <= n && n <= c.raw.b)
        .collect();
    hits.sort_by_key(|c| (c.raw.b - c.raw.a, c.file, c.line));
    let rows: Vec<&port::Row> = cx
        .rows()
        .iter()
        .filter(|r| {
            r.lines()
                .any(|(l, _)| l == n && port::row_line_counts(ix, r, l))
        })
        .collect();
    let ranges = hits.iter().filter(|c| c.raw.range).count();
    let total = hits.len() + rows.len();
    if total == 0 {
        w!(
            out,
            "PORT: 0 citations cover line {n}: no comment gives the number or a range around \
             it, and no row of the port's data names it"
        );
        near_cited(cx, n, out);
    } else {
        w!(
            out,
            "PORT: {} line {n} (narrowest first): {} the number, {} a range around it, {}",
            if total == 1 {
                "1 citation covers".to_string()
            } else {
                format!("{total} citations cover")
            },
            verb(hits.len() - ranges, "comment gives", "comments give"),
            verb(ranges, "comment gives", "comments give"),
            verb(
                rows.len(),
                "row of the port's data names it",
                "rows of the port's data name it"
            )
        );
    }
    let max = cx.max.unwrap_or(15);
    for c in hits.iter().take(max) {
        let file = &rs[c.file as usize];
        let text = file.text.lines().nth(c.line as usize - 1).unwrap_or("");
        let how = if c.raw.range {
            format!("inside the cited range {}", c.label())
        } else {
            format!("cited as {}", c.label())
        };
        w!(
            out,
            "  {how} at {}:{}: {}",
            file.rel,
            c.line,
            clip(text, 100)
        );
    }
    more(out, max.min(hits.len()), hits.len());
    for r in rows.iter().take(max) {
        let at = r.lines().find(|(l, _)| *l == n).map_or(r.at, |(_, at)| at);
        w!(
            out,
            "  table row at {}:{at}: {}{}",
            rs[r.file as usize].rel,
            r.label(),
            row_tail(ix, r)
        );
    }
    more(out, max.min(rows.len()), rows.len());
    // The docs: the number itself, or a range that holds it.
    let docs = cx.docs();
    let dh = mentions(docs, &n.to_string());
    let mut around: Vec<(u32, u32, (u32, u32), &str)> = Vec::new();
    for (fi, f) in docs.iter().enumerate() {
        for (k, l) in f.text.lines().enumerate() {
            if !l.bytes().any(|c| c.is_ascii_digit()) {
                continue;
            }
            for found in port::scan(l, 1, ix.last_line(), &|_| true) {
                let c = &found.cite;
                if c.range && c.a <= n && n <= c.b && c.b - c.a <= 3000 && c.a != n && c.b != n {
                    around.push((fi as u32, k as u32 + 1, (c.a, c.b), l));
                }
            }
        }
    }
    w!(
        out,
        "DOCS: {} {n}, {} a range around it",
        verb(dh.len(), "line holds", "lines hold"),
        verb(around.len(), "holds", "hold")
    );
    let max = cx.max.unwrap_or(10);
    print_hits(out, docs, &dh, max);
    for (fi, line, (a, b), text) in around.iter().take(max) {
        w!(
            out,
            "  inside the range {a}-{b} at {}:{line}: {}",
            docs[*fi as usize].rel,
            clip(text, 100)
        );
    }
    more(out, max.min(around.len()), around.len());
}

/// "1 comment gives", "3 comments give".
fn verb(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

/// What a row says besides its label: the function it names, and what is
/// wrong with its lines.
fn row_tail(ix: &Index, r: &port::Row) -> String {
    let mut s = String::new();
    if !r.function.is_empty() {
        let _ = write!(s, "  (function {})", r.function);
    }
    if r.test {
        s.push_str("  (test code)");
    }
    if let Some(p) = port::row_problem(ix, r) {
        let _ = write!(s, "  !! {p}");
    }
    s
}

/// Where the port points at one line: the narrowest comment first, then
/// the rows; "file:line [cited lines]".
fn places_of(cx: &Ctx, l: u32, max: usize) -> Vec<String> {
    let ix = &cx.ix;
    let rs = cx.rs();
    let mut hits: Vec<_> = cx
        .cites()
        .iter()
        .filter(|c| c.usable(ix) && c.raw.a <= l && l <= c.raw.b)
        .collect();
    hits.sort_by_key(|c| (c.raw.b - c.raw.a, c.file, c.line));
    let mut v: Vec<String> = hits
        .iter()
        .map(|c| format!("{}:{} [{}]", rs[c.file as usize].rel, c.line, c.label()))
        .collect();
    for r in cx.rows() {
        if let Some((_, at)) = r
            .lines()
            .find(|&(n, _)| n == l && port::row_line_counts(ix, r, n))
        {
            v.push(format!("{}:{at} [table row]", rs[r.file as usize].rel));
        }
    }
    let n = v.len();
    v.truncate(max);
    if n > max {
        v.push(format!("+{} more", n - max));
    }
    v
}

/// For a line nothing cites: the cited lines next to it. The blocks it
/// stands in, when the line that opens one of them is cited (a comment
/// that cites an `If` line often means what stands under it), and the
/// nearest cited lines above and below in the same function.
fn near_cited(cx: &Ctx, n: u32, out: &mut String) {
    let ix = &cx.ix;
    let ev = evidence(cx, false);
    let cited = |l: u32| ev.comment[l as usize] || ev.table[l as usize];
    let Some(si) = ix.stmt_at(n).filter(|&si| ix.stmts[si].line == n) else {
        return;
    };
    let func = ix.func_at(n);
    let (from, to) = match func {
        Some(f) => ix.body(f),
        None => (0, ix.stmts.len()),
    };
    // The blocks around the line, the innermost first.
    let arms = crate::expr::Arms::new(ix, from, to);
    let mut a = arms.of(si);
    while a != 0 && a != u32::MAX {
        let arm = *arms.arm(a);
        a = arm.parent;
        for head in [arm.head, arm.open] {
            let st = &ix.stmts[head];
            if head == si || !cited(st.line) {
                continue;
            }
            let end = ix.stmts[crate::flow::block_end(ix, arm.open)].line;
            w!(
                out,
                "  it stands under {} `{}` (block {}-{end}), and that line is cited: {}",
                st.line,
                clip(&st.text, 60),
                ix.stmts[arm.open].line,
                places_of(cx, st.line, 2).join("; ")
            );
            a = 0;
            break;
        }
    }
    let (lo, hi) = match func {
        Some(f) => (ix.funcs[f as usize].start, ix.funcs[f as usize].end),
        None => (n.saturating_sub(200).max(1), (n + 200).min(ix.last_line())),
    };
    let above = (lo..n).rev().find(|&l| cited(l));
    let below = (n + 1..=hi).find(|&l| cited(l));
    let scope = match func {
        Some(f) => format!("in {}", ix.funcs[f as usize].name),
        None => "within 200 lines".to_string(),
    };
    if above.is_none() && below.is_none() {
        w!(out, "  no line {scope} is cited at all");
        return;
    }
    w!(out, "  the nearest cited lines {scope}:");
    for (l, word) in [(above, "above"), (below, "below")] {
        if let Some(l) = l {
            w!(
                out,
                "    {l} ({} {word}): {}",
                count(l.abs_diff(n) as usize, "line"),
                places_of(cx, l, 2).join("; ")
            );
        }
    }
}

// ----------------------------------------------------------------- func

const XML_METHODS: &[&str] = &[
    "SAVE",
    "LOAD",
    "LOADXML",
    "SELECTNODES",
    "SELECTSINGLENODE",
    "CREATEELEMENT",
    "CREATENODE",
    "CREATETEXTNODE",
    "APPENDCHILD",
    "REMOVECHILD",
    "INSERTBEFORE",
    "REPLACECHILD",
    "SETATTRIBUTE",
    "GETATTRIBUTE",
    "TRANSFORMNODE",
    "CLONENODE",
];

/// What a statement does that an outline should show.
fn events(ix: &Index, st: &Stmt) -> Vec<String> {
    let mut tags: Vec<String> = Vec::new();
    let mut add = |t: String| {
        if !tags.contains(&t) {
            tags.push(t);
        }
    };
    for i in 0..st.toks.len() {
        if st.toks[i].k != K::Ident || !st.is_op(i + 1, "(") {
            continue;
        }
        let up = st.t(i).to_ascii_uppercase();
        if i > 0 && st.is_op(i - 1, ".") {
            if XML_METHODS.contains(&up.as_str()) {
                add("xml".into());
            }
            continue;
        }
        let tag = if let Some(&f) = ix.func_by_name.get(&up) {
            if ix.is_own(f) {
                "call"
            } else if up.starts_with("_XML") {
                "xml"
            } else if up.starts_with("_FILE") {
                "file"
            } else if is_gui_create(&up) {
                "gui"
            } else if up.contains("MSGBOX") {
                "ask"
            } else {
                continue;
            }
        } else if matches!(
            up.as_str(),
            "MSGBOX" | "INPUTBOX" | "FILEOPENDIALOG" | "FILESAVEDIALOG" | "FILESELECTFOLDER"
        ) {
            "ask"
        } else if up.starts_with("FILE") || up.starts_with("DIR") || up.starts_with("INI") {
            "file"
        } else if is_gui_create(&up) {
            "gui"
        } else if matches!(
            up.as_str(),
            "RUN" | "RUNWAIT" | "SHELLEXECUTE" | "SHELLEXECUTEWAIT"
        ) {
            "run"
        } else if up.starts_with("INET") {
            "net"
        } else {
            continue;
        };
        add(tag.into());
    }
    if modops::is_write(st) {
        add("modop".into());
    }
    let from = ix.calls.partition_point(|c| c.line < st.line);
    for c in ix.calls[from..].iter().take_while(|c| c.line == st.line) {
        if c.kind == CallKind::ByName {
            add(format!("on {}", ix.funcs[c.callee as usize].name));
        }
    }
    for (p, decl) in writes_of(st) {
        if decl == Decl::Local {
            continue;
        }
        if let Some(v) = ix.find_var(st.t(p))
            && ix.globals.contains(&v)
            && !ix.is_local_at(st.func, v, st.line)
        {
            add(format!("set ${}", ix.var_names[v as usize]));
        }
    }
    tags
}

/// What the ModOp writes of one line are, for the outline: the Type (all
/// of them when the ways differ), then GUID and Path of the first way.
fn modop_tag(rows: &[&ModOpRow]) -> Option<String> {
    let first = rows.first()?;
    if only_looks(first) {
        return Some("looks for <ModOp".into());
    }
    let mut types: Vec<&str> = Vec::new();
    for r in rows {
        let t = if r.type_.is_empty() { "\"\"" } else { &r.type_ };
        if !types.contains(&t) {
            types.push(t);
        }
    }
    // `_XMLSETATTRIB` and `_XMLDELETEATTR` change a ModOp that is there.
    if first.via.eq_ignore_ascii_case("_XMLDELETEATTR") {
        return Some(format!("modop: {}", first.note));
    }
    let sets = first.via.eq_ignore_ascii_case("_XMLSETATTRIB");
    let mut text = String::from(if sets { "modop: sets" } else { "modop" });
    if !(sets && first.type_ == "-") {
        text.push_str(&format!(" Type={}", types.join("|")));
    }
    if let Some(g) = &first.guid {
        text.push_str(&format!(" GUID={}", clip(g, 24)));
    }
    if let Some(p) = &first.path {
        text.push_str(&format!(" Path={}", clip(p, 60)));
    }
    let ways: BTreeSet<&str> = rows.iter().map(|r| r.note.as_str()).collect();
    if rows.iter().any(|r| r.slot != first.slot) {
        text.push_str(" (and more; see `writes`)");
    } else if ways.len() > 1 {
        text.push_str(&format!(" ({} ways; see `writes`)", rows.len()));
    }
    if rows.iter().any(|r| r.dropped) {
        text.push_str(" NOT WRITTEN");
    }
    Some(text)
}

struct Block {
    open: (u32, String),
    open_shown: bool,
    branch: Option<(u32, String)>,
    branch_shown: bool,
}

pub fn func(cx: &Ctx, name: &str, full: bool, out: &mut String) {
    let ix = &cx.ix;
    let Some((_, f)) = need_func(cx, name, out) else {
        return;
    };
    if full {
        for l in f.start..=f.end {
            w!(out, "{l}: {}", ix.lines[l as usize]);
        }
        return;
    }
    w!(
        out,
        "{}-{}  Func {}({})  [{} lines]",
        f.start,
        f.end,
        f.name,
        f.params,
        f.len()
    );
    let mut stack: Vec<Block> = Vec::new();
    let mut shown = 0;
    let body = &ix.stmts[f.stmts.0 as usize..f.stmts.1 as usize];
    let (modop_rows, _) = modops::rows_of_function(ix, f);
    for st in body.iter().skip(1) {
        if st.head() == "ENDFUNC" {
            break;
        }
        let (opens, branch, closes) = block_effect(st);
        // A branch word with no open block is shown like any other line.
        let branch = branch && !stack.is_empty();
        let mut tags = events(ix, st);
        // A line that writes a ModOp says which: the arrays it hands over
        // do not show it.
        if let Some(tag) = tags.iter_mut().find(|t| *t == "modop") {
            let rows: Vec<&ModOpRow> = modop_rows.iter().filter(|r| r.line == st.line).collect();
            if let Some(text) = modop_tag(&rows) {
                *tag = text;
            }
        }
        if branch && let Some(top) = stack.last_mut() {
            top.branch = Some((st.line, clip(&st.text, 120)));
            top.branch_shown = false;
        }
        if opens {
            stack.push(Block {
                open: (st.line, clip(&st.text, 120)),
                open_shown: false,
                branch: None,
                branch_shown: false,
            });
        }
        if !tags.is_empty() {
            // Show the conditions this line stands under, once each.
            let depth_of_line = stack.len();
            for (d, b) in stack.iter_mut().enumerate() {
                let is_self = (opens || branch) && d + 1 == depth_of_line;
                let note = |on: bool| {
                    if on {
                        format!("  [{}]", tags.join(", "))
                    } else {
                        String::new()
                    }
                };
                if !b.open_shown {
                    b.open_shown = true;
                    let mine = is_self && opens;
                    w!(
                        out,
                        "{:5} {}{}{}",
                        b.open.0,
                        "  ".repeat(d),
                        b.open.1,
                        note(mine)
                    );
                    shown += 1;
                }
                if let Some((line, text)) = &b.branch
                    && !b.branch_shown
                {
                    b.branch_shown = true;
                    let mine = is_self && branch;
                    w!(out, "{line:5} {}{text}{}", "  ".repeat(d), note(mine));
                    shown += 1;
                }
            }
            if !(opens || branch) {
                let pad = "  ".repeat(stack.len());
                w!(
                    out,
                    "{:5} {pad}{}  [{}]",
                    st.line,
                    clip(&st.text, 120),
                    tags.join(", ")
                );
                shown += 1;
            }
        }
        if closes {
            stack.pop();
        }
    }
    w!(
        out,
        "{:5} EndFunc  ({shown} of {} lines shown; `func {} --full` for all)",
        f.end,
        f.len(),
        f.name
    );
}

// ------------------------------------------------------ callers, callees

/// How often each function is named, by the kind of use: direct calls,
/// by name (AdlibRegister, HotKeySet ...), as a value, and the same word as
/// a text elsewhere. `only`: count for that function alone.
pub fn call_tally(ix: &Index, only: Option<u32>) -> Vec<[u32; 4]> {
    let mut t = vec![[0u32; 4]; ix.funcs.len()];
    for c in &ix.calls {
        if only.is_some_and(|f| f != c.callee) {
            continue;
        }
        let k = match c.kind {
            CallKind::Call => 0,
            CallKind::ByName => 1,
            CallKind::ByRef => 2,
            CallKind::ByNameMaybe => 3,
        };
        t[c.callee as usize][k] += 1;
    }
    t
}

/// "12 calls, 1 by name, ... from 9 places" for one function.
fn caller_counts(ix: &Index, fi: u32) -> String {
    let t = call_tally(ix, Some(fi))[fi as usize];
    let from: BTreeSet<_> = ix
        .calls
        .iter()
        .filter(|c| c.callee == fi)
        .map(|c| c.caller)
        .collect();
    let mut s = format!("{} calls", t[0]);
    for (k, what) in [
        (1, "by name"),
        (2, "as a value"),
        (3, "by name? (the same word as a text)"),
    ] {
        if t[k] > 0 {
            let _ = write!(s, ", {} {what}", t[k]);
        }
    }
    let _ = write!(s, ", from {} places", from.len());
    s
}

/// The real calls of names that are no functions of the file (built-ins
/// of AutoIt): for each name, in the order given, the (statement, token)
/// places where the word stands alone, is followed by `(`, and is no method
/// of an object (`$O.Run(`). A text that holds the word is no call, and
/// neither is a longer name: `NRUN(`, `SHOWFIRSTRUN(`.
pub fn builtin_calls(ix: &Index, names: &[String]) -> Vec<Vec<(usize, usize)>> {
    let mut out: Vec<Vec<(usize, usize)>> = vec![Vec::new(); names.len()];
    let upper: Vec<String> = names
        .iter()
        .map(|n| n.trim().to_ascii_uppercase())
        .collect();
    for (si, st) in ix.stmts.iter().enumerate() {
        for i in 0..st.toks.len() {
            if st.toks[i].k != K::Ident || !st.is_op(i + 1, "(") || (i > 0 && st.is_op(i - 1, "."))
            {
                continue;
            }
            let word = st.t(i);
            for (k, name) in upper.iter().enumerate() {
                if word.eq_ignore_ascii_case(name) {
                    out[k].push((si, i));
                }
            }
        }
    }
    out
}

/// (in the program's own code, in library code) of some places.
fn own_and_lib(ix: &Index, lines: impl Iterator<Item = u32>) -> (usize, usize) {
    let (mut own, mut lib) = (0, 0);
    for l in lines {
        if l >= ix.own_from {
            own += 1;
        } else {
            lib += 1;
        }
    }
    (own, lib)
}

fn calls_word(n: usize) -> &'static str {
    if n == 1 { "call: " } else { "calls:" }
}

/// `callers --count A B ..`: one line for each name with its real calls.
pub fn callers_count(cx: &Ctx, names: &[String], out: &mut String) {
    let ix = &cx.ix;
    let built = builtin_calls(ix, names);
    let width = names.iter().map(|n| n.len()).max().unwrap_or(0);
    for (name, sites) in names.iter().zip(&built) {
        match ix.find_func(name) {
            Some(fi) => {
                let f = &ix.funcs[fi as usize];
                let of = |k: CallKind| {
                    ix.calls
                        .iter()
                        .filter(move |c| c.callee == fi && c.kind == k)
                };
                let (own, lib) = own_and_lib(ix, of(CallKind::Call).map(|c| c.line));
                let by_name = of(CallKind::ByName).count();
                let mut line = format!(
                    "{:<width$}  {:>4} {} {own} in own code, {lib} in library code   (function {}-{})",
                    f.name,
                    own + lib,
                    calls_word(own + lib),
                    f.start,
                    f.end
                );
                if by_name > 0 {
                    let _ = write!(line, "   + {by_name} by name");
                }
                w!(out, "{line}");
            }
            None => {
                let (own, lib) = own_and_lib(ix, sites.iter().map(|&(si, _)| ix.stmts[si].line));
                let shown = sites
                    .first()
                    .map_or(name.as_str(), |&(si, i)| ix.stmts[si].t(i));
                let what = if sites.is_empty() {
                    "no function of the file, and never called"
                } else {
                    "a built-in"
                };
                w!(
                    out,
                    "{shown:<width$}  {:>4} {} {own} in own code, {lib} in library code   ({what})",
                    own + lib,
                    calls_word(own + lib)
                );
            }
        }
    }
    w!(
        out,
        "a call = the word alone followed by `(`; a text or a longer name that holds the word is \
         not counted. own code = from line {}.",
        ix.own_from
    );
}

pub fn callers(cx: &Ctx, name: &str, out: &mut String) {
    let ix = &cx.ix;
    if ix.find_func(name).is_none() {
        let sites = builtin_calls(ix, &[name.to_string()]).remove(0);
        if let Some(&(si, i)) = sites.first() {
            let (own, lib) = own_and_lib(ix, sites.iter().map(|&(si, _)| ix.stmts[si].line));
            w!(
                out,
                "{} is no function of the file: a built-in of AutoIt. {}: {own} in the \
                 program's own code (from line {}), {lib} in library code",
                ix.stmts[si].t(i),
                count(sites.len(), "real call"),
                ix.own_from
            );
            w!(
                out,
                "(the word alone, followed by `(`; a text or a longer name that holds it is not \
                 counted)"
            );
            let max = cx.max.unwrap_or(400);
            for &(si, _) in sites.iter().take(max) {
                let st = &ix.stmts[si];
                w!(
                    out,
                    "{:5}  {:<28} {}",
                    st.line,
                    ix.func_name_at(st.line),
                    clip(&st.text, 110)
                );
            }
            more(out, max.min(sites.len()), sites.len());
            let key = name.trim().to_ascii_uppercase();
            let near: Vec<&str> = ix
                .funcs
                .iter()
                .filter(|f| f.name.contains(&key))
                .map(|f| f.name.as_str())
                .take(15)
                .collect();
            if !near.is_empty() {
                w!(
                    out,
                    "functions of the file whose names hold the word (other functions, not counted \
                     here): {}",
                    near.join(", ")
                );
            }
            return;
        }
    }
    let Some((fi, f)) = need_func(cx, name, out) else {
        return;
    };
    let sites: Vec<_> = ix.calls.iter().filter(|c| c.callee == fi).collect();
    w!(
        out,
        "{} ({}-{}): {}",
        f.name,
        f.start,
        f.end,
        caller_counts(ix, fi)
    );
    let max = cx.max.unwrap_or(400);
    for c in sites.iter().take(max) {
        let via = |what: &str| {
            if c.via.is_empty() {
                what.to_string()
            } else {
                format!("{what} ({})", c.via)
            }
        };
        let kind = match c.kind {
            CallKind::Call => "call".to_string(),
            CallKind::ByName => via("by name"),
            CallKind::ByNameMaybe => via("by name?"),
            CallKind::ByRef => via("as a value"),
        };
        w!(
            out,
            "{:5}  {:<28} {:<10} {}",
            c.line,
            ix.func_name_at(c.line),
            kind,
            clip(&ix.lines[c.line as usize], 100)
        );
    }
    more(out, max.min(sites.len()), sites.len());
}

pub fn callees(cx: &Ctx, name: &str, out: &mut String) {
    let ix = &cx.ix;
    let Some((fi, f)) = need_func(cx, name, out) else {
        return;
    };
    // Own functions by how they are named: a call, by name, as a value.
    let mut own: Vec<(u32, Vec<u32>, CallKind)> = Vec::new();
    let mut lib: BTreeMap<&str, usize> = BTreeMap::new();
    // What names a function and does not run it.
    let mut not_run: Vec<String> = Vec::new();
    for c in ix.calls.iter().filter(|c| c.caller == Some(fi)) {
        let callee = &ix.funcs[c.callee as usize].name;
        if !c.runs() {
            not_run.push(match c.kind {
                CallKind::ByNameMaybe => format!("{callee} ({}, a text)", c.line),
                _ => format!("{callee} ({}, handed to {})", c.line, c.via),
            });
            continue;
        }
        if !ix.is_own(c.callee) {
            *lib.entry(callee).or_default() += 1;
            continue;
        }
        match own.iter_mut().find(|o| o.0 == c.callee && o.2 == c.kind) {
            Some(o) => o.1.push(c.line),
            None => own.push((c.callee, vec![c.line], c.kind)),
        }
    }
    w!(
        out,
        "{} ({}-{}) calls {} own functions and {} library functions",
        f.name,
        f.start,
        f.end,
        own.iter().map(|o| o.0).collect::<BTreeSet<_>>().len(),
        lib.len()
    );
    for (callee, lines, kind) in &own {
        let g = &ix.funcs[*callee as usize];
        let how = match kind {
            CallKind::Call => "",
            CallKind::ByRef => "  as a value",
            _ => "  by name",
        };
        w!(
            out,
            "  {:<30} {:>5}-{:<5} x{:<3} at {}{how}",
            g.name,
            g.start,
            g.end,
            lines.len(),
            lines_list(lines, 12)
        );
    }
    if !lib.is_empty() {
        let list: Vec<String> = lib.iter().map(|(n, c)| format!("{n} x{c}")).collect();
        w!(out, "  library: {}", list.join(", "));
    }
    if !not_run.is_empty() {
        w!(
            out,
            "  not counted (names a function, does not run it): {}",
            not_run.join(", ")
        );
    }
}

// --------------------------------------------------------------- global

/// How a global is declared.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GlobalKind {
    Global,
    Const,
    Enum,
    /// No declaring line: first written at the top level.
    Implicit,
}

impl GlobalKind {
    pub fn word(self) -> &'static str {
        match self {
            GlobalKind::Global => "global",
            GlobalKind::Const => "const",
            GlobalKind::Enum => "enum",
            GlobalKind::Implicit => "implicit",
        }
    }
}

/// The uses of one global. `global`, `about` and `dump globals` all count
/// with this.
pub struct Tally<'a> {
    /// The lines that declare it: `Global`, or `Enum`, `Const`, `Dim`,
    /// `Local` at the top level.
    pub decls: Vec<u32>,
    pub kind: GlobalKind,
    /// Its value when it is a constant: an Enum member, a `Const`, or a
    /// global that gets a literal where it is declared and is never
    /// written again.
    pub value: Option<String>,
    /// For an Enum member: its place in the line, and how many the line has.
    pub member: Option<(usize, usize)>,
    /// Per function the lines that write it: assignments, and hand-overs
    /// to a `ByRef` parameter that the called function writes.
    pub writers: Vec<(Option<u32>, Vec<u32>)>,
    pub readers: Vec<(Option<u32>, Vec<u32>)>,
    /// How many of the writer lines assign to it themselves.
    pub direct: usize,
    /// Every hand-over to a `ByRef` parameter.
    pub handed: &'a [HandOver],
    /// Functions in which the name is their own Local or parameter.
    pub local_in: Vec<u32>,
}

impl Tally<'_> {
    pub fn writer_lines(&self) -> usize {
        self.writers.iter().map(|w| w.1.len()).sum()
    }
    pub fn reader_lines(&self) -> usize {
        self.readers.iter().map(|w| w.1.len()).sum()
    }
    /// The lines that change it through a `ByRef` parameter.
    pub fn byref_lines(&self, ix: &Index) -> Vec<u32> {
        let mut lines: Vec<u32> = self
            .handed
            .iter()
            .filter(|h| h.does == ByRefDoes::Writes)
            .map(|h| ix.stmts[h.stmt as usize].line)
            .collect();
        lines.dedup();
        lines
    }
}

/// How the line declares the variable, and its value when it is a constant.
fn decl_info(
    ix: &Index,
    var: u32,
    line: u32,
) -> (GlobalKind, Option<String>, Option<(usize, usize)>, bool) {
    let none = (GlobalKind::Global, None, None, false);
    let Some(st) = ix.stmt_at(line).map(|i| &ix.stmts[i]) else {
        return none;
    };
    let ws = writes_of(st);
    let Some(&(p, _)) = ws.iter().find(|(p, _)| ix.find_var(st.t(*p)) == Some(var)) else {
        return none;
    };
    let first = ws[0].0;
    if let Some(e) = enum_line(st)
        && let Some(k) = e.members.iter().position(|m| m.0 == p)
    {
        return (
            GlobalKind::Enum,
            Some(e.show(&e.members[k].1)),
            Some((k + 1, e.members.len())),
            true,
        );
    }
    let j = skip_index(st, p + 1);
    let end = item_end(st, j);
    let text = if st.is_op(j, "=") {
        let shown = match signed_number(st, j + 1, end) {
            Some(v) => show_number(v),
            None => text_of(st, j + 1, end).to_string(),
        };
        Some(shown)
    } else {
        None
    };
    if (0..first).any(|i| st.is(i, K::Ident, "CONST")) {
        return (GlobalKind::Const, text, None, true);
    }
    // A plain global: its first value counts as a value only when it is a
    // literal (a number, a text, a keyword).
    let literal = st.is_op(j, "=")
        && (signed_number(st, j + 1, end).is_some()
            || (j + 2 == end && matches!(st.toks[j + 1].k, K::Str | K::Ident)));
    (GlobalKind::Global, text, None, literal)
}

/// Counts the uses of one global from all the places that name it.
pub fn tally<'a>(ix: &Index, fx: &'a Facts, var: u32, refs: &[&VarRef]) -> Tally<'a> {
    let mut t = Tally {
        decls: Vec::new(),
        kind: GlobalKind::Implicit,
        value: None,
        member: None,
        writers: Vec::new(),
        readers: Vec::new(),
        direct: 0,
        handed: fx.handed(var),
        local_in: Vec::new(),
    };
    fn add(by: &mut Vec<(Option<u32>, Vec<u32>)>, func: Option<u32>, line: u32) {
        match by.iter_mut().find(|b| b.0 == func) {
            Some(b) => {
                if !b.1.contains(&line) {
                    b.1.push(line)
                }
            }
            None => by.push((func, vec![line])),
        }
    }
    for r in refs {
        if !ix.is_global_use(r) {
            if let Some(f) = r.func
                && !t.local_in.contains(&f)
            {
                t.local_in.push(f);
            }
            continue;
        }
        // A declaration: `Global` anywhere; `Enum`, `Const`, `Dim`, `Local`
        // at the top level (`ReDim` changes a variable that exists).
        let declares = r.write
            && (r.decl == Decl::Global
                || (r.func.is_none()
                    && r.decl != Decl::None
                    && !ix
                        .stmt_at(r.line)
                        .is_some_and(|i| ix.stmts[i].is(0, K::Ident, "REDIM"))));
        if declares {
            if t.decls.last() != Some(&r.line) {
                t.decls.push(r.line);
            }
            // Inside a function the line runs whenever the function does:
            // with a value it assigns, with dimensions it makes the array
            // anew ("Declaring the same variable name again will erase all
            // array values and reset the dimensions", AutoIt help, keyword
            // Dim). So it is a writer as well. At the top level it runs
            // once, at the start: that is the declaration alone.
            if r.func.is_some() && r.sets {
                add(&mut t.writers, r.func, r.line);
            }
        } else if r.write {
            // `Dim $X` in a function, for a global of that name: without a
            // value and without dimensions it changes nothing.
            if r.sets {
                add(&mut t.writers, r.func, r.line);
            }
        } else {
            add(&mut t.readers, r.func, r.line);
        }
    }
    t.direct = t.writer_lines();
    for h in t.handed.iter().filter(|h| h.does == ByRefDoes::Writes) {
        let st = &ix.stmts[h.stmt as usize];
        add(&mut t.writers, st.func, st.line);
    }
    for w in &mut t.writers {
        w.1.sort_unstable();
    }
    t.writers.sort_by_key(|w| w.1[0]);
    if let Some(&d) = t.decls.first() {
        let (kind, value, member, constant) = decl_info(ix, var, d);
        t.kind = kind;
        t.member = member;
        // A plain global is a constant only when nothing writes it again.
        let fixed = constant
            && (kind != GlobalKind::Global || (t.writers.is_empty() && t.decls.len() == 1));
        t.value = if fixed { value } else { None };
    }
    t
}

/// All the places that name a variable, in file order.
fn refs_of(ix: &Index, var: u32) -> Vec<&VarRef> {
    ix.refs.iter().filter(|r| r.var == var).collect()
}

/// "7 lines in 5 places" with what came through a ByRef parameter.
fn writers_line(ix: &Index, t: &Tally) -> String {
    let total = t.writer_lines();
    let byref = t.byref_lines(ix).len();
    let mut s = format!(
        "{} in {}",
        count(total, "line"),
        count(t.writers.len(), "place")
    );
    if byref > 0 && t.direct == 0 {
        s.push_str(", all through a ByRef parameter");
    } else if byref > 0 {
        let _ = write!(s, ", {byref} of them through a ByRef parameter");
    }
    s
}

/// Where a function writes its `ByRef` parameter: the line that assigns to
/// it, or the hand-overs that lead to that line.
fn how_written(ix: &Index, fx: &Facts, func: u32, param: usize) -> String {
    let mut s = String::new();
    let (mut func, mut param) = (func, param);
    for _ in 0..8 {
        match fx.writes_param(func, param) {
            Some(ParamWrite::Here(line)) => {
                let _ = write!(s, "at {line}");
                return s;
            }
            Some(ParamWrite::Through {
                line,
                callee,
                param: p,
            }) => {
                let _ = write!(
                    s,
                    "hands it on at {line} to {}, which writes it ",
                    ix.funcs[callee as usize].name
                );
                (func, param) = (callee, p);
            }
            None => break,
        }
    }
    s.push_str("further on");
    s
}

/// The lines of `global` that say what kind of global it is and its value.
fn kind_lines(ix: &Index, t: &Tally, out: &mut String) {
    if t.decls.is_empty() {
        w!(out, "  no declaring line; first written at the top level");
    }
    for (k, d) in t.decls.iter().enumerate() {
        let text = clip(&ix.lines[*d as usize], 120);
        match (k, t.kind, t.member) {
            (0, GlobalKind::Enum, Some((pos, of))) => {
                w!(
                    out,
                    "  Enum member, declared {d}, value {} (position {pos} of {of} in: {text})",
                    t.value.as_deref().unwrap_or("?")
                );
            }
            _ => {
                w!(out, "  declared {d} in {}: {text}", ix.func_name_at(*d));
                // A declaring line in a function that gives a value or
                // dimensions is run, and writes, every time.
                if t.writers.iter().any(|w| w.0.is_some() && w.1.contains(d)) {
                    w!(
                        out,
                        "      it stands in a function and gives a value or dimensions: it runs \
                         whenever the function does, and is counted among the writers too"
                    );
                }
            }
        }
    }
    match (t.kind, &t.value) {
        (GlobalKind::Const, Some(v)) => {
            w!(out, "  value: {v}  (a constant)");
        }
        (GlobalKind::Global, Some(v)) => {
            w!(out, "  value: {v}  (no line writes it again)");
        }
        _ => {}
    }
}

pub fn global(cx: &Ctx, name: &str, out: &mut String) {
    let ix = &cx.ix;
    let Some(v) = ix.find_var(name).filter(|v| ix.globals.contains(v)) else {
        w!(
            out,
            "no global `${}` in the original.",
            name.trim_start_matches('$')
        );
        if let Some(v) = ix.find_var(name) {
            // Assigned in functions only, never declared Global: AutoIt
            // makes such a name a local of each function.
            let mut by: Vec<(Option<u32>, usize)> = Vec::new();
            for r in ix.refs.iter().filter(|r| r.var == v) {
                match by.iter_mut().find(|b| b.0 == r.func) {
                    Some(b) => b.1 += 1,
                    None => by.push((r.func, 1)),
                }
            }
            let names: Vec<String> = by
                .iter()
                .take(12)
                .map(|(f, n)| {
                    format!(
                        "{} x{n}",
                        f.map_or("<top level>", |f| &ix.funcs[f as usize].name)
                    )
                })
                .collect();
            w!(
                out,
                "it is a local variable of {} functions: {}{}",
                by.len(),
                names.join(", "),
                if by.len() > 12 { " ..." } else { "" }
            );
            return;
        }
        let key = name.trim_start_matches('$').to_ascii_uppercase();
        let near: Vec<String> = ix
            .globals
            .iter()
            .map(|g| &ix.var_names[*g as usize])
            .filter(|n| n.contains(&key))
            .map(|n| format!("${n}"))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .take(15)
            .collect();
        if !near.is_empty() {
            w!(out, "globals holding it: {}", near.join(" "));
        }
        return;
    };
    let fx = cx.facts();
    let refs = refs_of(ix, v);
    let t = tally(ix, fx, v, &refs);
    let max = cx.max.unwrap_or(20);
    w!(out, "GLOBAL ${}", ix.var_names[v as usize]);
    kind_lines(ix, &t, out);
    let name_of = |f: &Option<u32>| f.map_or("<top level>", |f| ix.funcs[f as usize].name.as_str());
    w!(out, "WRITERS: {}", writers_line(ix, &t));
    for (f, lines) in &t.writers {
        w!(out, "  {:<30} {}", name_of(f), lines_list(lines, max));
    }
    if !t.handed.is_empty() {
        let mut all: Vec<u32> = t
            .handed
            .iter()
            .map(|h| ix.stmts[h.stmt as usize].line)
            .collect();
        all.dedup();
        w!(
            out,
            "CHANGED THROUGH A ByRef PARAMETER: {} (of {} that hand it to a ByRef parameter)",
            count(t.byref_lines(ix).len(), "line"),
            all.len()
        );
        let shown = cx.max.unwrap_or(60);
        for h in t.handed.iter().take(shown) {
            let st = &ix.stmts[h.stmt as usize];
            let callee = &ix.funcs[h.callee as usize];
            let p = &fx.params[h.callee as usize][h.param as usize];
            let does = match h.does {
                ByRefDoes::Writes => {
                    format!(
                        "writes it ({})",
                        how_written(ix, fx, h.callee, h.param as usize)
                    )
                }
                ByRefDoes::Reads => "does not write it (a reader only)".to_string(),
                ByRefDoes::Const => "Const ByRef: cannot write".to_string(),
            };
            w!(
                out,
                "  {:5}  {:<26} {} parameter {}: {}ByRef ${}  - {does}",
                st.line,
                ix.func_name_at(st.line),
                callee.name,
                h.param + 1,
                if p.constant { "Const " } else { "" },
                p.name
            );
        }
        more(out, shown.min(t.handed.len()), t.handed.len());
    }
    w!(
        out,
        "READERS: {} in {}",
        count(t.reader_lines(), "line"),
        count(t.readers.len(), "place")
    );
    for (f, lines) in &t.readers {
        w!(out, "  {:<30} {}", name_of(f), lines_list(lines, max));
    }
    if !t.local_in.is_empty() {
        let names: Vec<&str> = t
            .local_in
            .iter()
            .take(12)
            .map(|f| ix.funcs[*f as usize].name.as_str())
            .collect();
        let tail = if t.local_in.len() > 12 { " ..." } else { "" };
        if t.writers.is_empty() && t.readers.is_empty() {
            w!(
                out,
                "every use of the name is a local: it is used in {}, in all of them as \
                 their own Local or parameter ({}{tail})",
                count(t.local_in.len(), "function"),
                names.join(", ")
            );
        } else {
            w!(
                out,
                "the name is also a Local or parameter of {}; their uses are not counted \
                 here: {}{tail}",
                count(t.local_in.len(), "function"),
                names.join(", ")
            );
        }
    }
}

// --------------------------------------------------------------- writes

/// Calls that look for a text and do not write it.
const READERS: &[&str] = &[
    "STRINGINSTR",
    "STRINGREGEXP",
    "STRINGLEFT",
    "STRINGMID",
    "STRINGSPLIT",
    "STRINGRIGHT",
    "STRINGREPLACE",
    "STRINGREGEXPREPLACE",
];

/// A `<ModOp` text that nothing takes (`-`) is compared with something, and
/// one inside a string function is looked for: neither is written.
fn only_looks(r: &ModOpRow) -> bool {
    r.via == "-" || READERS.iter().any(|k| r.via.eq_ignore_ascii_case(k))
}

pub fn writes(cx: &Ctx, name: Option<&str>, out: &mut String) {
    let ix = &cx.ix;
    let mut only = None;
    if let Some(n) = name {
        let Some((fi, _)) = need_func(cx, n, out) else {
            return;
        };
        only = Some(fi);
    }
    let mut all: Vec<ModOpRow> = Vec::new();
    let mut by_name: Vec<&str> = Vec::new();
    let mut missing: Vec<&str> = Vec::new();
    for (fi, f) in ix.funcs.iter().enumerate() {
        if only.is_some_and(|o| o as usize != fi) {
            continue;
        }
        let (rows, trouble) = modops::rows_of_function(ix, f);
        match trouble {
            Trouble::None => {}
            Trouble::Names => by_name.push(&f.name),
            Trouble::Missing => missing.push(&f.name),
        }
        all.extend(rows);
    }
    if only.is_none() {
        for st in ix.stmts.iter().filter(|st| st.func.is_none()) {
            all.extend(modops::rows_of_statement(st));
        }
        all.sort_by_key(|r| r.line);
    }
    let (looks, rows): (Vec<ModOpRow>, Vec<ModOpRow>) = all.into_iter().partition(only_looks);

    // One write can have several rows, one for each way it is reached with.
    let writes: BTreeSet<(u32, u32)> = rows.iter().map(|r| (r.line, r.slot)).collect();
    let count = |f: &dyn Fn(&ModOpRow) -> bool| -> usize {
        let set: BTreeSet<(u32, u32)> = rows
            .iter()
            .filter(|r| f(r))
            .map(|r| (r.line, r.slot))
            .collect();
        set.len()
    };
    let is_node = |r: &ModOpRow| r.via.eq_ignore_ascii_case("_XMLCREATECHILDWATTR");
    let is_attr = |r: &ModOpRow| {
        r.via.eq_ignore_ascii_case("_XMLSETATTRIB") || r.via.eq_ignore_ascii_case("_XMLDELETEATTR")
    };
    let funcs: BTreeSet<_> = rows.iter().map(|r| ix.func_at(r.line)).collect();
    w!(
        out,
        "{} ModOp writes in {} functions{}: {} as text (\"<ModOp ...\" in a string), {} as a node \
         (_XMLCREATECHILDWATTR), {} changes of an attribute (_XMLSETATTRIB, _XMLDELETEATTR)",
        writes.len(),
        funcs.len(),
        name.map(|n| format!(" (only {})", n.to_ascii_uppercase()))
            .unwrap_or_default(),
        count(&|r| !is_node(r) && !is_attr(r)),
        count(&is_node),
        count(&is_attr)
    );
    w!(
        out,
        "GUID and Path: literal, variable, mixed, or - when the write gives none; as written, \
         {{..}} stands for what is not a literal. `Type at N`: the line that holds the Type text."
    );
    w!(
        out,
        "{:>5}  {:<24} {:<20} {:<16} {:<8} {:<8} GUID and Path as written",
        "line",
        "function",
        "written by",
        "Type",
        "GUID",
        "Path"
    );
    let text_max = cx.max.unwrap_or(70);
    // An empty text is written `""`, to tell it from no text at all.
    let shown = |text: &str, max: usize| -> String {
        if text.is_empty() {
            "\"\"".to_string()
        } else {
            clip(text, max)
        }
    };
    for r in &rows {
        let mut tail = String::new();
        if let Some(g) = &r.guid {
            tail.push_str(&format!("GUID={}  ", shown(g, text_max.min(24))));
        }
        if let Some(p) = &r.path {
            tail.push_str(&format!("Path={}  ", shown(p, text_max)));
        }
        let mut notes: Vec<String> = Vec::new();
        if r.type_line != r.line {
            notes.push(format!("Type at {}", r.type_line));
        }
        if !r.note.is_empty() {
            notes.push(r.note.clone());
        }
        if !notes.is_empty() {
            tail.push_str(&format!("({})", notes.join("; ")));
        }
        w!(
            out,
            "{:>5}  {:<24} {:<20} {:<16} {:<8} {:<8} {}",
            r.line,
            clip(ix.func_name_at(r.line), 24),
            clip(&r.via, 20),
            shown(&r.type_, 16),
            kind_of(r.guid.as_deref()),
            kind_of(r.path.as_deref()),
            tail.trim_end()
        );
    }
    // Each write once for each spelling it can have.
    let mut by: BTreeMap<&str, BTreeSet<(u32, u32)>> = BTreeMap::new();
    for r in rows.iter().filter(|r| !r.dropped) {
        by.entry(&r.type_).or_default().insert((r.line, r.slot));
    }
    w!(
        out,
        "Type spellings, as written (- = the write gives no Type; \"\" = an empty text; \
         {{..}} = not a literal; ? = not found):"
    );
    for (t, set) in by {
        w!(out, "  {:>4}  {}", set.len(), shown(t, 60));
    }
    let dropped: BTreeSet<u32> = rows.iter().filter(|r| r.dropped).map(|r| r.line).collect();
    if !dropped.is_empty() {
        let at: Vec<u32> = dropped.into_iter().collect();
        w!(
            out,
            "NOT WRITTEN, and not counted above (see the row): {}",
            lines_list(&at, cx.max.unwrap_or(30))
        );
    }
    if !by_name.is_empty() {
        w!(
            out,
            "more ways through the function than could be told apart; its variables are shown \
             by name, not by what they hold, in: {}",
            by_name.join(", ")
        );
    }
    if !missing.is_empty() {
        w!(
            out,
            "more ways through the function than could be told apart; rows of some ways may \
             be missing in: {}",
            missing.join(", ")
        );
    }
    if !looks.is_empty() {
        let at: Vec<u32> = looks.iter().map(|r| r.line).collect();
        w!(
            out,
            "left out, {} lines only look for <ModOp (StringInStr, StringLeft ... = \"<ModOp\"): {}",
            at.len(),
            lines_list(&at, cx.max.unwrap_or(30))
        );
    }
}

// ---------------------------------------------------------------- cover

/// What the port says about the lines of the original.
pub struct Evidence {
    /// A comment of the port gives the line's number, alone or in a range.
    pub comment: Vec<bool>,
    /// A row of the port's data names the line (`line: N`).
    pub table: Vec<bool>,
    /// For each function: the comments that cite a line of it.
    pub sites: Vec<u32>,
    /// For each function: the rows that name a line of it.
    pub rows: Vec<u32>,
    /// For each function: the places that hold its name where no line
    /// number points into it.
    pub names: Vec<u32>,
    /// (function, file, line of the Rust file): a line number there points
    /// into the function.
    pointed: std::collections::HashSet<(u32, u32, u32)>,
}

impl Evidence {
    pub fn cited(&self, l: u32) -> bool {
        self.comment[l as usize] || self.table[l as usize]
    }
    /// A place that holds the name of a function and no line number of it.
    pub fn by_name_only(&self, n: &port::Named) -> bool {
        !self.pointed.contains(&(n.func, n.file, n.line))
    }
}

/// Reads the port once: comments, rows and, when wanted, names.
pub fn evidence(cx: &Ctx, with_names: bool) -> Evidence {
    let ix = &cx.ix;
    let n = ix.lines.len() + 1;
    let mut ev = Evidence {
        comment: vec![false; n],
        table: vec![false; n],
        sites: vec![0; ix.funcs.len()],
        rows: vec![0; ix.funcs.len()],
        names: vec![0; ix.funcs.len()],
        pointed: std::collections::HashSet::new(),
    };
    for c in cx.cites().iter().filter(|c| c.usable(ix)) {
        let mut last = None;
        for l in c.raw.a..=c.raw.b {
            ev.comment[l as usize] = true;
            let f = ix.func_at(l);
            if let Some(fi) = f
                && f != last
            {
                ev.sites[fi as usize] += 1;
                ev.pointed.insert((fi, c.file, c.line));
                last = f;
            }
        }
    }
    for r in cx.rows() {
        let mut last = None;
        for (l, at) in r.lines() {
            if !port::row_line_counts(ix, r, l) {
                continue;
            }
            ev.table[l as usize] = true;
            if let Some(fi) = ix.func_at(l) {
                ev.pointed.insert((fi, r.file, at));
                ev.pointed.insert((fi, r.file, r.function_at));
                if last != Some(fi) {
                    ev.rows[fi as usize] += 1;
                    last = Some(fi);
                }
            }
        }
    }
    if with_names {
        for nm in cx.named() {
            if ev.by_name_only(nm) {
                ev.names[nm.func as usize] += 1;
            }
        }
    }
    ev
}

const COVER_NOTE: &str = "\"cited\" = the port points at the line: a comment gives its number, \
alone or in a range, or a row of the port's data names it (`line: N` in a ...Spec literal; kind \
\"table\"). It does NOT mean the line is ported, or ported correctly.";

const NAMES_NOTE: &str = "~ = by name only: the function's name stands in a comment or a text of \
the port, at a place where no line number points into the function. Weak: it does not say which \
lines were looked at, and a short name may be a plain word there. `--no-names` leaves it out.";

/// Some lines as "3 5-9 12".
fn spans(lines: impl Iterator<Item = u32>) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut run: Option<(u32, u32)> = None;
    let mut put = |r: (u32, u32)| {
        out.push(if r.0 == r.1 {
            r.0.to_string()
        } else {
            format!("{}-{}", r.0, r.1)
        });
    };
    for l in lines {
        run = match run {
            Some((a, b)) if l == b + 1 => Some((a, l)),
            Some(r) => {
                put(r);
                Some((l, l))
            }
            None => Some((l, l)),
        };
    }
    if let Some(r) = run {
        put(r);
    }
    out.join(" ")
}

/// Which list of never cited functions `cover` is asked for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Uncited {
    No,
    All,
    /// Only the functions that can run.
    Reachable,
}

pub fn cover(cx: &Ctx, list: Uncited, no_names: bool, one: Option<&str>, out: &mut String) {
    let ix = &cx.ix;
    let list_kind = list;
    let uncited = list_kind != Uncited::No;
    if let Some(name) = one {
        let Some((fi, f)) = need_func(cx, name, out) else {
            return;
        };
        let ev = evidence(cx, !no_names);
        let n = (f.start..=f.end).filter(|l| ev.cited(*l)).count();
        let only_table: Vec<u32> = (f.start..=f.end)
            .filter(|l| ev.table[*l as usize] && !ev.comment[*l as usize])
            .collect();
        let mut head = format!(
            "{} ({}-{}): {} lines, {n} cited ({} by comments, {} more by table rows only); {}, {}",
            f.name,
            f.start,
            f.end,
            f.len(),
            n - only_table.len(),
            only_table.len(),
            count(ev.sites[fi as usize] as usize, "citing comment"),
            count(ev.rows[fi as usize] as usize, "table row")
        );
        if !no_names {
            let _ = write!(
                head,
                "; ~{} it without a line number",
                verb(ev.names[fi as usize] as usize, "place names", "places name")
            );
        }
        w!(out, "{head}");
        w!(out, "{COVER_NOTE}");
        if !no_names && ev.names[fi as usize] > 0 {
            w!(out, "{NAMES_NOTE}");
        }
        w!(out, "`port {}` lists every citing place.", f.name);
        if !only_table.is_empty() {
            w!(
                out,
                "lines only a table row names: {}",
                clip(&spans(only_table.iter().copied()), 160)
            );
        }
        w!(
            out,
            "lines nothing points at:{}",
            if n as u32 == f.len() { " none" } else { "" }
        );
        let mut l = f.start;
        while l <= f.end {
            if ev.cited(l) {
                l += 1;
                continue;
            }
            let from = l;
            while l <= f.end && !ev.cited(l) {
                l += 1;
            }
            let span = if l - 1 == from {
                from.to_string()
            } else {
                format!("{from}-{}", l - 1)
            };
            w!(
                out,
                "  {span:<12} {:>4} lines   {}",
                l - from,
                clip(&ix.lines[from as usize], 90)
            );
        }
        return;
    }
    let ev = evidence(cx, !no_names);
    let own: Vec<(usize, &Func)> = ix
        .funcs
        .iter()
        .enumerate()
        .filter(|(i, _)| ix.is_own(*i as u32))
        .collect();
    let count_of = |f: &Func| (f.start..=f.end).filter(|l| ev.cited(*l)).count() as u32;
    let table_only = |f: &Func| {
        (f.start..=f.end)
            .filter(|l| ev.table[*l as usize] && !ev.comment[*l as usize])
            .count() as u32
    };
    let total: u32 = own.iter().map(|(_, f)| f.len()).sum();
    let total_cited: u32 = own.iter().map(|(_, f)| count_of(f)).sum();
    let total_table: u32 = own.iter().map(|(_, f)| table_only(f)).sum();
    let never: Vec<&(usize, &Func)> = own.iter().filter(|(_, f)| count_of(f) == 0).collect();
    let never_lines: u32 = never.iter().map(|(_, f)| f.len()).sum();
    let top = |l: &u32| ix.func_at(*l).is_none();
    let top_level = (ix.own_from..=ix.last_line()).filter(top).count();
    let top_cited = (ix.own_from..=ix.last_line())
        .filter(|l| top(l) && ev.cited(*l))
        .count();
    w!(
        out,
        "COVERAGE of the original's own code (lines {}-{}) by the line numbers the port gives",
        ix.own_from,
        ix.last_line()
    );
    w!(out, "{COVER_NOTE}");
    w!(
        out,
        "functions {}   lines in functions {total}   cited lines {total_cited} ({:.1}%): {} by \
         comments, {total_table} more by table rows only   never cited: {} functions, \
         {never_lines} lines",
        own.len(),
        100.0 * f64::from(total_cited) / f64::from(total.max(1)),
        total_cited - total_table,
        never.len()
    );
    let (rows, _) = rows_about(cx);
    let row_lines = rows
        .iter()
        .flat_map(|r| {
            r.lines()
                .filter(move |(l, _)| port::row_line_counts(ix, r, *l))
        })
        .count();
    w!(
        out,
        "top level (globals, start-up): {top_level} lines, {top_cited} cited   read: {} citations \
         in comments, {row_lines} line numbers in {} table rows, in {} files",
        cx.cites().len(),
        rows.len(),
        cx.rs().len()
    );
    if !no_names {
        let named = never.iter().filter(|(i, _)| ev.names[*i] > 0).count();
        w!(
            out,
            "by name: of the {} never cited functions, {} named in the port all the same.",
            never.len(),
            verb(named, "is", "are")
        );
        w!(out, "{NAMES_NOTE}");
    }
    if uncited {
        let reach = cx.reach();
        let dead: Vec<u32> = never
            .iter()
            .filter(|(i, _)| !reach.live(*i as u32))
            .map(|(_, f)| f.len())
            .collect();
        let dead_lines: u32 = dead.iter().sum();
        let mut list = never;
        let mut never_lines = never_lines;
        if list_kind == Uncited::Reachable {
            list.retain(|(i, _)| reach.live(*i as u32));
            never_lines -= dead_lines;
            w!(
                out,
                "REACHABLE only: left out {} that can never run ({dead_lines} lines; `reach --dead` \
                 lists them with the reason). Left: {}, {never_lines} lines",
                count(dead.len(), "function"),
                count(list.len(), "function")
            );
        } else if !dead.is_empty() {
            w!(
                out,
                "{} of these ({dead_lines} lines) can never run: no way leads there from the \
                 top-level code. `cover --uncited --reachable` lists only the others.",
                count(dead.len(), "function")
            );
        }
        list.sort_by_key(|(_, f)| (std::cmp::Reverse(f.len()), f.start));
        // Library code that stands among the program's own functions.
        let lib: Vec<u32> = list
            .iter()
            .filter(|(_, f)| f.name.starts_with('_'))
            .map(|(_, f)| f.len())
            .collect();
        if !lib.is_empty() {
            let lib_lines: u32 = lib.iter().sum();
            w!(
                out,
                "{} of them ({lib_lines} lines) have a name that starts with `_`: most likely library \
                 code kept among the program's own. Without them: {} functions, {} lines",
                lib.len(),
                list.len() - lib.len(),
                never_lines - lib_lines
            );
        }
        w!(out, "never cited, largest first:");
        if no_names {
            w!(out, "{:>5}  {:<11}  name", "lines", "range");
        } else {
            w!(
                out,
                "{:>5}  {:<11}  {:>6}  name",
                "lines",
                "range",
                "~named"
            );
        }
        let max = cx.max.unwrap_or(list.len());
        for (i, f) in list.iter().take(max) {
            let named = match (no_names, ev.names[*i]) {
                (true, _) => String::new(),
                (false, 0) => format!("  {:>6}", ""),
                (false, n) => format!("  {:>6}", format!("~{n}")),
            };
            w!(
                out,
                "{:>5}  {:>5}-{:<5}{named}  {}",
                f.len(),
                f.start,
                f.end,
                f.name
            );
        }
        more(out, max.min(list.len()), list.len());
        // The functions that only rows of the port's data point into.
        let mut rows_only: Vec<(&Func, u32)> = own
            .iter()
            .filter(|(i, _)| list_kind != Uncited::Reachable || reach.live(*i as u32))
            .map(|(_, f)| (*f, count_of(f)))
            .filter(|(f, c)| *c > 0 && *c == table_only(f))
            .collect();
        if !rows_only.is_empty() {
            rows_only.sort_by_key(|(f, c)| (std::cmp::Reverse(f.len() - c), f.start));
            let lines: u32 = rows_only.iter().map(|(f, _)| f.len()).sum();
            let named: u32 = rows_only.iter().map(|(_, c)| c).sum();
            w!(
                out,
                "cited by table rows only: {}, {lines} lines, {named} of them named by a row. No \
                 comment of the port points into them: a row names a control they make, and \
                 their other lines are as open as those above.",
                count(rows_only.len(), "function")
            );
            w!(
                out,
                "{:>5}  {:<11}  {:>6}  name",
                "lines",
                "range",
                "by row"
            );
            let max = cx.max.unwrap_or(rows_only.len());
            for (f, c) in rows_only.iter().take(max) {
                w!(
                    out,
                    "{:>5}  {:>5}-{:<5}  {c:>6}  {}",
                    f.len(),
                    f.start,
                    f.end,
                    f.name
                );
            }
            more(out, max.min(rows_only.len()), rows_only.len());
        }
        return;
    }
    w!(
        out,
        "columns: cited = lines a comment or a table row points at; table = those of them that \
         only a table row names; sites = comments that cite a line of the function{}",
        if no_names {
            ""
        } else {
            "; ~names = places that only name it"
        }
    );
    if no_names {
        w!(
            out,
            "{:<11}  {:>5} {:>5} {:>4} {:>5} {:>5}  name",
            "range",
            "lines",
            "cited",
            "%",
            "table",
            "sites"
        );
    } else {
        w!(
            out,
            "{:<11}  {:>5} {:>5} {:>4} {:>5} {:>5} {:>6}  name",
            "range",
            "lines",
            "cited",
            "%",
            "table",
            "sites",
            "~names"
        );
    }
    for (i, f) in &own {
        let c = count_of(f);
        let named = match (no_names, ev.names[*i]) {
            (true, _) => String::new(),
            (false, 0) => format!(" {:>6}", ""),
            (false, n) => format!(" {:>6}", format!("~{n}")),
        };
        w!(
            out,
            "{:>5}-{:<5}  {:>5} {:>5} {:>4.0} {:>5} {:>5}{named}  {}",
            f.start,
            f.end,
            f.len(),
            c,
            100.0 * f64::from(c) / f64::from(f.len()),
            table_only(f),
            ev.sites[*i],
            f.name
        );
    }
}

// ----------------------------------------------------------------- port

/// "crates/modtool-gui" of "crates/modtool-gui/src/app.rs", and the rest.
fn crate_of(rel: &str) -> (&str, &str) {
    let mut cut = 0;
    let mut slashes = 0;
    for (i, c) in rel.bytes().enumerate() {
        if c == b'/' {
            slashes += 1;
            if slashes == 2 {
                cut = i;
                break;
            }
        }
    }
    if cut == 0 {
        return ("", rel);
    }
    (&rel[..cut], &rel[cut + 1..])
}

/// `port <FUNC>`: every place of the port that points at a line of the
/// function, grouped by crate.
pub fn port_func(cx: &Ctx, name: &str, no_names: bool, out: &mut String) {
    let ix = &cx.ix;
    let Some((fi, f)) = need_func(cx, name, out) else {
        return;
    };
    let rs = cx.rs();
    let ev = evidence(cx, !no_names);
    let inside = |l: u32| f.start <= l && l <= f.end;
    let mut cites: Vec<&port::Cite> = cx
        .cites()
        .iter()
        .filter(|c| c.usable(ix) && c.raw.a <= f.end && c.raw.b >= f.start)
        .collect();
    cites.sort_by_key(|c| (rs[c.file as usize].rel.as_str(), c.line, c.raw.a));
    let rows: Vec<&port::Row> = cx
        .rows()
        .iter()
        .filter(|r| {
            r.lines()
                .any(|(l, _)| inside(l) && port::row_line_counts(ix, r, l))
        })
        .collect();
    let cited = (f.start..=f.end).filter(|l| ev.cited(*l)).count();
    let files: BTreeSet<u32> = cites.iter().map(|c| c.file).collect();
    w!(
        out,
        "PORT of {} ({}-{}, {}): {} its lines in {}, {} a line of it; {cited} of its lines \
         are pointed at",
        f.name,
        f.start,
        f.end,
        count(f.len() as usize, "line"),
        verb(cites.len(), "comment cites", "comments cite"),
        count(files.len(), "file"),
        verb(rows.len(), "table row names", "table rows name")
    );
    // The comments, by crate.
    let mut k = 0;
    while k < cites.len() {
        let (krate, _) = crate_of(&rs[cites[k].file as usize].rel);
        let end = (k..cites.len())
            .find(|&j| crate_of(&rs[cites[j].file as usize].rel).0 != krate)
            .unwrap_or(cites.len());
        let group = &cites[k..end];
        let in_files: BTreeSet<u32> = group.iter().map(|c| c.file).collect();
        w!(
            out,
            "{krate}: {} in {}",
            count(group.len(), "citation"),
            count(in_files.len(), "file")
        );
        let place = |c: &port::Cite| format!("{}:{}", crate_of(&rs[c.file as usize].rel).1, c.line);
        let wide = group.iter().map(|c| place(c).len()).max().unwrap_or(0);
        let wide_label = group.iter().map(|c| c.label().len()).max().unwrap_or(0) + 2;
        for c in group {
            let text = rs[c.file as usize]
                .text
                .lines()
                .nth(c.line as usize - 1)
                .unwrap_or("");
            w!(
                out,
                "  {:<wide$}  {:<wide_label$}  {}",
                place(c),
                format!("[{}]", c.label()),
                clip(text, 110)
            );
        }
        k = end;
    }
    if !rows.is_empty() {
        w!(
            out,
            "TABLE ROWS (a line number in the port's data, `line: N`): {}",
            rows.len()
        );
        let max = cx.max.unwrap_or(30);
        for r in rows.iter().take(max) {
            let lines: Vec<u32> = r.lines().map(|(l, _)| l).filter(|l| inside(*l)).collect();
            let at = r
                .lines()
                .find(|(l, _)| inside(*l))
                .map_or(r.at, |(_, at)| at);
            w!(
                out,
                "  {}:{at}  [{}]  {}{}",
                rs[r.file as usize].rel,
                spans(lines.into_iter()),
                r.label(),
                row_tail(ix, r)
            );
        }
        more(out, max.min(rows.len()), rows.len());
    }
    if !no_names {
        let names: Vec<&port::Named> = cx
            .named()
            .iter()
            .filter(|n| n.func == fi && ev.by_name_only(n))
            .collect();
        w!(
            out,
            "BY NAME ONLY (~): {} the name where no line number points into the function",
            verb(names.len(), "place holds", "places hold")
        );
        if !names.is_empty() {
            w!(out, "{NAMES_NOTE}");
        }
        let max = cx.max.unwrap_or(30);
        for n in names.iter().take(max) {
            let file = &rs[n.file as usize];
            let text = file.text.lines().nth(n.line as usize - 1).unwrap_or("");
            w!(out, "  ~ {}:{}: {}", file.rel, n.line, clip(text, 110));
        }
        more(out, max.min(names.len()), names.len());
    }
    let not: Vec<u32> = (f.start..=f.end).filter(|l| !ev.cited(*l)).collect();
    if not.is_empty() {
        w!(
            out,
            "NOT CITED: none - every line of the function is pointed at"
        );
    } else {
        w!(
            out,
            "NOT CITED: {} of the function: {}   (`cover --func {}` shows their text)",
            count(not.len(), "line"),
            clip(&spans(not.iter().copied()), 200),
            f.name
        );
    }
}

// ---------------------------------------------------------------- cites

/// The rows of the port's data with a line number that counts as a
/// citation of the original, and how many rows have numbers of which none
/// does (made-up rows of tests: `line: 1, function: "TEST"`).
fn rows_about(cx: &Ctx) -> (Vec<&port::Row>, usize) {
    let ix = &cx.ix;
    let mut left = 0;
    let rows = cx
        .rows()
        .iter()
        .filter(|r| {
            let any = r.lines().next().is_some();
            let counts = r.lines().any(|(l, _)| port::row_line_counts(ix, r, l));
            left += usize::from(any && !counts);
            counts
        })
        .collect();
    (rows, left)
}

/// `cites --tables`: the line numbers that stand in the port's data.
fn cites_tables(cx: &Ctx, out: &mut String) {
    let ix = &cx.ix;
    let rs = cx.rs();
    let (rows, left) = rows_about(cx);
    let counted: usize = rows
        .iter()
        .map(|r| {
            r.lines()
                .filter(|(l, _)| port::row_line_counts(ix, r, *l))
                .count()
        })
        .sum();
    let flagged: Vec<(&port::Row, String)> = rows
        .iter()
        .filter_map(|r| Some((*r, port::row_problem(ix, r)?)))
        .collect();
    w!(
        out,
        "{} of the port's data name {} of the original (`line: N`, `source_line: N`, \
         `init_lines: &[..]` in a struct literal); {} flagged",
        count(rows.len(), "row"),
        count(counted, "line"),
        flagged.len()
    );
    w!(
        out,
        "a number counts when it is a line of the original's own code ({}-{}), or a line of the \
         function the row names. A row is flagged when its `line` lies outside the function it \
         names, or a number of it outside the original.",
        ix.own_from,
        ix.last_line()
    );
    if left > 0 {
        w!(
            out,
            "{} a number that is no such line (made-up rows, as tests write them): left out.",
            verb(left, "more literal has", "more literals have")
        );
    }
    let mut by: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for r in &rows {
        let e = by.entry(r.ty.as_str()).or_default();
        e.0 += 1;
        e.1 += usize::from(r.test);
    }
    w!(out, "{:>5} {:>8}  type of the literal", "rows", "in tests");
    for (ty, (n, t)) in &by {
        w!(out, "{n:>5} {t:>8}  {ty}");
    }
    let mut per: BTreeMap<u32, usize> = BTreeMap::new();
    for r in &rows {
        *per.entry(r.file).or_default() += 1;
    }
    w!(out, "{:>5}  file", "rows");
    for (f, n) in &per {
        w!(out, "{n:>5}  {}", rs[*f as usize].rel);
    }
    w!(
        out,
        "flagged:{}",
        if flagged.is_empty() { " none" } else { "" }
    );
    let max = cx.max.unwrap_or(flagged.len());
    for (r, why) in flagged.iter().take(max) {
        w!(
            out,
            "{}:{}: [{}] {}: {why}",
            rs[r.file as usize].rel,
            r.at,
            spans(r.lines().map(|(l, _)| l)),
            r.label()
        );
    }
    more(out, max.min(flagged.len()), flagged.len());
}

pub fn cites(cx: &Ctx, bad: bool, all: bool, skipped: bool, tables: bool, out: &mut String) {
    let ix = &cx.ix;
    let rs = cx.rs();
    let cites = cx.cites();
    if tables {
        return cites_tables(cx, out);
    }
    if skipped {
        let left = cx.skipped();
        w!(
            out,
            "{} five-digit numbers in Rust comments were NOT taken as citations:",
            left.len()
        );
        let mut by: BTreeMap<&str, usize> = BTreeMap::new();
        for s in left {
            *by.entry(s.why).or_default() += 1;
        }
        for (why, n) in &by {
            w!(out, "  {n:>4}  {why}");
        }
        for s in left {
            let text = rs[s.file as usize]
                .text
                .lines()
                .nth(s.line as usize - 1)
                .unwrap_or("");
            w!(
                out,
                "{}:{}: [{}] {}: {}",
                rs[s.file as usize].rel,
                s.line,
                s.number,
                s.why,
                clip(text, 100)
            );
        }
        return;
    }
    let flagged: Vec<_> = cites.iter().filter(|c| !c.problems.is_empty()).collect();
    let ranges = cites.iter().filter(|c| c.raw.range).count();
    w!(
        out,
        "{} citations in Rust comments ({} ranges, {} single lines) in {} of {} files; {} flagged",
        cites.len(),
        ranges,
        cites.len() - ranges,
        cites.iter().map(|c| c.file).collect::<BTreeSet<_>>().len(),
        rs.len(),
        flagged.len()
    );
    w!(
        out,
        "a citation = a five-digit number in a comment that is a line of the original's own code ({}-{}), or of its",
        ix.own_from,
        ix.last_line()
    );
    w!(
        out,
        "libraries when a function is named before it. {} numbers were left out as values (`cites --skipped`).",
        cx.skipped().len()
    );
    let (rows, _) = rows_about(cx);
    w!(
        out,
        "besides the comments, {} of the port's data name lines of the original (`line: N` in a \
         struct literal); {} of them flagged (`cites --tables`).",
        count(rows.len(), "row"),
        rows.iter()
            .filter(|r| port::row_problem(ix, r).is_some())
            .count()
    );
    let mut kinds: BTreeMap<&str, usize> = BTreeMap::new();
    for c in &flagged {
        for p in &c.problems {
            let k = if p.starts_with("names") {
                "names another function"
            } else if p.starts_with("starts in") && p.ends_with("names both)") {
                "starts in one function, ends in another; the comment names both"
            } else if p.starts_with("starts in") {
                "starts in one function, ends in another"
            } else if p.starts_with("longer") {
                "longer than 3000 lines"
            } else if p.starts_with("outside") {
                "outside the original"
            } else {
                "reversed"
            };
            *kinds.entry(k).or_default() += 1;
        }
    }
    for (k, n) in &kinds {
        w!(out, "  {n:>4}  {k}");
    }
    let line_of = |c: &crate::port::Cite| {
        let text = rs[c.file as usize]
            .text
            .lines()
            .nth(c.line as usize - 1)
            .unwrap_or("");
        clip(text, 100)
    };
    if all {
        for c in cites {
            let mark = if c.problems.is_empty() { " " } else { "!" };
            w!(
                out,
                "{mark} {}:{}: [{}] {}",
                rs[c.file as usize].rel,
                c.line,
                c.label(),
                line_of(c)
            );
        }
        return;
    }
    if !bad {
        let mut per: BTreeMap<u32, (usize, usize)> = BTreeMap::new();
        for c in cites {
            let e = per.entry(c.file).or_default();
            e.0 += 1;
            e.1 += usize::from(!c.problems.is_empty());
        }
        w!(out, "{:>5} {:>7}  file", "cites", "flagged");
        for (f, (n, b)) in per {
            w!(out, "{n:>5} {b:>7}  {}", rs[f as usize].rel);
        }
        w!(out, "flagged:");
    }
    for c in &flagged {
        w!(
            out,
            "{}:{}: [{}] {}",
            rs[c.file as usize].rel,
            c.line,
            c.label(),
            c.problems.join("; ")
        );
        w!(out, "    {}", line_of(c));
    }
}

// ---------------------------------------------------------------- where

pub fn where_(cx: &Ctx, text: &str, out: &mut String) {
    let ix = &cx.ix;
    let orig: Vec<u32> = (1..=ix.last_line())
        .filter(|l| find_ci(&ix.lines[*l as usize], text).is_some())
        .collect();
    let scan = |files: &[SrcFile]| -> Vec<(u32, u32, String)> {
        let mut hits = Vec::new();
        for (fi, f) in files.iter().enumerate() {
            if find_ci(&f.text, text).is_none() {
                continue;
            }
            for (n, l) in f.text.lines().enumerate() {
                if find_ci(l, text).is_some() {
                    hits.push((fi as u32, n as u32 + 1, clip(l, 110)));
                }
            }
        }
        hits
    };
    let (rs, docs): (&[SrcFile], &[SrcFile]) = if cx.root.is_some() {
        (cx.rs(), cx.docs())
    } else {
        (&[], &[])
    };
    let (port, doc) = (scan(rs), scan(docs));
    w!(
        out,
        "`{text}`: original {} lines, port {} lines, docs {} lines",
        orig.len(),
        port.len(),
        doc.len()
    );
    // A name and `(`: the text also stands in longer names and in texts.
    let word = text.trim().strip_suffix('(').map(str::trim_end);
    if let Some(name) =
        word.filter(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'))
    {
        let calls: Vec<u32> = match ix.find_func(name) {
            Some(fi) => ix
                .calls
                .iter()
                .filter(|c| c.callee == fi && c.kind == CallKind::Call)
                .map(|c| c.line)
                .collect(),
            None => builtin_calls(ix, &[name.to_string()])
                .remove(0)
                .iter()
                .map(|&(si, _)| ix.stmts[si].line)
                .collect(),
        };
        let (own, lib) = own_and_lib(ix, calls.iter().copied());
        // The functions of the file whose names end with the word.
        let key = name.to_ascii_uppercase();
        let longer: Vec<String> = ix
            .funcs
            .iter()
            .filter(|f| f.name.len() > key.len() && f.name.ends_with(&key))
            .map(|f| format!("{}(", f.name))
            .take(6)
            .collect();
        let such = if longer.is_empty() {
            String::new()
        } else {
            format!(" (here: {})", longer.join(", "))
        };
        w!(
            out,
            "note: this finds the text anywhere, also at the end of a longer name{such} and \
             inside a text. Real calls of {name}: {} ({own} in own code, {lib} in library code) \
             - `callers {name}` lists them, `callers --count {name}` counts them.",
            calls.len()
        );
    }
    let max = cx.max.unwrap_or(40);
    w!(out, "ORIGINAL");
    for l in orig.iter().take(max) {
        w!(
            out,
            "  {l} {}: {}",
            ix.func_name_at(*l),
            clip(&ix.lines[*l as usize], 110)
        );
    }
    more(out, max.min(orig.len()), orig.len());
    for (title, files, hits) in [("PORT", rs, &port), ("DOCS", docs, &doc)] {
        w!(out, "{title}");
        for (f, l, t) in hits.iter().take(max) {
            w!(out, "  {}:{l}: {t}", files[*f as usize].rel);
        }
        more(out, max.min(hits.len()), hits.len());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::tests::{ctx, lines_in};

    const BYREF: &str = r#"Global $LIST[1], $SEEN, $FIXED, $TWO
Func ADD(ByRef $ARR, $V)
ReDim $ARR[UBound($ARR) + 1]
$ARR[UBound($ARR) - 1] = $V
EndFunc
Func LOOK(ByRef $ARR)
Return UBound($ARR)
EndFunc
Func FIND(Const ByRef $ARR, $V)
Return 0
EndFunc
Func OUTER(ByRef $A)
INNER($A)
EndFunc
Func INNER(ByRef $B)
$B = 5
EndFunc
Func USE()
ADD($LIST, 1)
LOOK($SEEN)
FIND($FIXED, 2)
OUTER($TWO)
$X = FIND($LIST, 1)
EndFunc
"#;

    fn said(cx: &Ctx, name: &str) -> String {
        let mut out = String::new();
        global(cx, name, &mut out);
        out
    }

    #[test]
    fn a_global_changed_through_a_byref_parameter_has_writers() {
        let cx = ctx(BYREF);
        // The function assigns to an element of the parameter and ReDims it.
        let out = said(&cx, "LIST");
        for want in [
            "WRITERS: 1 line in 1 place, all through a ByRef parameter",
            "  USE                            19",
            "CHANGED THROUGH A ByRef PARAMETER: 1 line (of 2 that hand it to a ByRef parameter)",
            "     19  USE                        ADD parameter 1: ByRef $ARR  - writes it (at 3)",
            "     23  USE                        FIND parameter 1: Const ByRef $ARR  - Const ByRef: cannot write",
            "READERS: 2 lines in 1 place",
        ] {
            assert!(out.contains(want), "missing `{want}` in:\n{out}");
        }
        // The function only reads the parameter: a reader, no writer.
        let out = said(&cx, "SEEN");
        for want in [
            "WRITERS: 0 lines in 0 places",
            "CHANGED THROUGH A ByRef PARAMETER: 0 lines (of 1 that hand it to a ByRef parameter)",
            "LOOK parameter 1: ByRef $ARR  - does not write it (a reader only)",
            "READERS: 1 line in 1 place",
        ] {
            assert!(out.contains(want), "missing `{want}` in:\n{out}");
        }
        // Const ByRef cannot be written.
        let out = said(&cx, "FIXED");
        assert!(out.contains("WRITERS: 0 lines in 0 places"), "{out}");
        assert!(
            out.contains("FIND parameter 1: Const ByRef $ARR  - Const ByRef: cannot write"),
            "{out}"
        );
        // Handed on to a second function that writes it: two steps.
        let out = said(&cx, "TWO");
        assert!(
            out.contains("WRITERS: 1 line in 1 place, all through a ByRef parameter"),
            "{out}"
        );
        assert!(
            out.contains(
                "OUTER parameter 1: ByRef $A  - writes it (hands it on at 13 to INNER, which \
                 writes it at 16)"
            ),
            "{out}"
        );
        // `idle` and `global` count with the same facts.
        let fx = cx.facts();
        let worth = |n: &str| fx.global(cx.ix.find_var(n).unwrap()).unwrap().worth;
        use crate::flow::Worth;
        assert_eq!(worth("LIST"), Worth::Live);
        assert_eq!(worth("TWO"), Worth::Live);
        assert_eq!(worth("SEEN"), Worth::Never);
        assert_eq!(worth("FIXED"), Worth::Never);
        let f = |n: &str| cx.ix.find_func(n).unwrap();
        use crate::flow::ParamWrite;
        assert_eq!(fx.writes_param(f("ADD"), 0), Some(ParamWrite::Here(3)));
        assert_eq!(
            fx.writes_param(f("OUTER"), 0),
            Some(ParamWrite::Through {
                line: 13,
                callee: f("INNER"),
                param: 0
            })
        );
        assert_eq!(fx.writes_param(f("LOOK"), 0), None);
        assert_eq!(fx.writes_param(f("FIND"), 0), None);
        // A parameter by value is the function's own copy.
        assert_eq!(fx.writes_param(f("ADD"), 1), None);
    }

    /// A small original (a numbered copy, so that its lines have five
    /// digits as the lines of the real one) and a port of it: comments
    /// that cite lines, rows of data that name lines, places that only
    /// name a function, and a page of the docs.
    fn ported() -> Ctx {
        let lines = [
            "Func _LIB()",
            "EndFunc",
            "Global $G = 1",
            "Func BUILD()",
            "$HWIN = GUICreate(\"Win\", 100, 100)",
            "$BTSAVE = GUICtrlCreateButton(\"Save\", 1, 1)",
            "$BTGONE = GUICtrlCreateButton(\"Gone\", 1, 30)",
            "GUICtrlSetState($BTGONE, 128)",
            "EndFunc",
            "Func SAVE($A)",
            "If $A Then",
            "FileDelete(\"a.txt\")",
            "MsgBox(0, \"t\", \"gone\")",
            "EndIf",
            "FileWrite(\"a.txt\", $A)",
            "Return 1",
            "EndFunc",
            "Func HELP()",
            "EndFunc",
            "Func NEVER()",
            "$G = 2",
            "EndFunc",
            "Func START()",
            "If Not FileExists(\"mods\") Then",
            "DirCreate(\"mods\")",
            "MsgBox(0, \"\", \"made\")",
            "EndIf",
            "$G = 3",
            "$G = 4",
            "EndFunc",
            "HELP()",
        ];
        let mut src = String::new();
        for (k, l) in lines.iter().enumerate() {
            src.push_str(&format!("{}: {l}\n", 50001 + k));
        }
        let save = concat!(
            "//! `SAVE` (50010-50017): writes the file.\n",
            "pub fn save() {\n",
            "    // 50011: only when asked\n",
            "    let name = \"SAVE\"; // the name alone, in a text\n",
            "}\n",
            "// as BUILD does; see the HELP page\n",
            "fn help() {} // a plain word\n",
        );
        let start = concat!(
            "pub fn start() {\n",
            "    // 50024\n",
            "    make_folder();\n",
            "    // START sets it twice\n",
            "    set(4); // 50029\n",
            "}\n",
        );
        let table = concat!(
            "pub const ROWS: &[ControlSpec] = &[\n",
            "    ControlSpec { instance: \"I1\", line: 50006, function: \"BUILD\", kind: Kind::Button, \
             var: \"$BTSAVE\", text_en: \"Save\", init_lines: &[] },\n",
            "    ControlSpec { instance: \"I2\", line: 50007, function: \"BUILD\", kind: Kind::Button, \
             var: \"$BTGONE\", text_en: \"Gone\", init_lines: &[50008] },\n",
            "    ControlSpec { instance: \"I3\", line: 50012, function: \"BUILD\", kind: Kind::Label, \
             var: \"\", text_en: \"\", init_lines: &[] },\n",
            "];\n",
            "pub const WIN: WindowSpec = WindowSpec { title: \"Win\", function: \"BUILD\", \
             source_line: 50005 };\n",
        );
        let fixture = "const T: ControlSpec = ControlSpec { instance: \"T\", line: 1, function: \
                       \"TEST_X\", kind: Kind::Label, var: \"\", text_en: \"\" };\n";
        let docs = "- `SAVE` 50010-50017 differs.\n- see 50013 too, and 50020\u{2013}50022.\n";
        ctx(&src).with_port(
            &[
                ("crates/app/src/save.rs", save),
                ("crates/app/src/start.rs", start),
                ("crates/gui/src/tables/win.rs", table),
                ("crates/gui/tests/fixture.rs", fixture),
            ],
            &[("docs/DIFFERENCES.md", docs)],
        )
    }

    #[test]
    fn cover_counts_comments_rows_and_marks_names() {
        let cx = ported();
        let mut out = String::new();
        cover(&cx, Uncited::No, false, None, &mut out);
        lines_in(
            &out,
            &[
                "COVERAGE of the original's own code (lines 50003-50031) by the line numbers the \
                 port gives",
                // 10 lines by comments (SAVE whole, 2 of START), 4 only by
                // rows of the table (the window, two buttons, a line that
                // sets one of them up).
                "functions 5   lines in functions 27   cited lines 14 (51.9%): 10 by comments, 4 \
                 more by table rows only   never cited: 2 functions, 5 lines",
                // The made-up row of the test file (`line: 1`) is not read
                // as a line of the original.
                "top level (globals, start-up): 2 lines, 0 cited   read: 4 citations in comments, \
                 5 line numbers in 4 table rows, in 4 files",
                "by name: of the 2 never cited functions, 1 is named in the port all the same.",
                "range        lines cited    % table sites ~names  name",
                "50004-50009      6     4   67     4     0     ~2  BUILD",
                "50010-50017      8     8  100     0     2     ~1  SAVE",
                "50018-50019      2     0    0     0     0     ~1  HELP",
                "50020-50022      3     0    0     0     0         NEVER",
                "50023-50030      8     2   25     0     2     ~1  START",
            ],
        );
        // Without the names: no mark, no column, no sentence about them.
        let mut out = String::new();
        cover(&cx, Uncited::No, true, None, &mut out);
        assert!(!out.contains('~') && !out.contains("by name"), "{out}");
        lines_in(
            &out,
            &[
                "range        lines cited    % table sites  name",
                "50004-50009      6     4   67     4     0  BUILD",
                "50018-50019      2     0    0     0     0  HELP",
            ],
        );
        let mut out = String::new();
        cover(&cx, Uncited::All, false, None, &mut out);
        lines_in(
            &out,
            &[
                // Only HELP is called from the top-level code (50031).
                "1 function of these (3 lines) can never run: no way leads there from the top-level \
                 code. `cover --uncited --reachable` lists only the others.",
                "never cited, largest first:",
                "lines  range        ~named  name",
                "3  50020-50022          NEVER",
                "2  50018-50019      ~1  HELP",
                // BUILD: rows name its window and two buttons, no comment
                // points into it.
                "cited by table rows only: 1 function, 6 lines, 4 of them named by a row. No \
                 comment of the port points into them: a row names a control they make, and their \
                 other lines are as open as those above.",
                "lines  range        by row  name",
                "6  50004-50009       4  BUILD",
            ],
        );
        let mut out = String::new();
        cover(&cx, Uncited::Reachable, false, None, &mut out);
        lines_in(
            &out,
            &[
                "REACHABLE only: left out 1 function that can never run (3 lines; `reach --dead` \
                 lists them with the reason). Left: 1 function, 2 lines",
                "never cited, largest first:",
                "2  50018-50019      ~1  HELP",
            ],
        );
        // Nothing calls NEVER and BUILD: not in the list of what can run.
        assert!(!out.contains("NEVER") && !out.contains("BUILD"), "{out}");
        let mut out = String::new();
        cover(&cx, Uncited::No, false, Some("BUILD"), &mut out);
        lines_in(
            &out,
            &[
                "BUILD (50004-50009): 6 lines, 4 cited (0 by comments, 4 more by table rows only); \
                 0 citing comments, 3 table rows; ~2 places name it without a line number",
                "lines only a table row names: 50005-50008",
                "lines nothing points at:",
                "50004           1 lines   Func BUILD()",
                "50009           1 lines   EndFunc",
            ],
        );
    }

    #[test]
    fn about_a_line_says_how_the_port_points_at_it() {
        let cx = ported();
        let said = |line: &str| {
            let mut out = String::new();
            about(&cx, line, false, &mut out);
            out
        };
        // A range around the line counts, in a comment and in the docs; so
        // does a row of the data, with what is wrong with it.
        lines_in(
            &said("50012"),
            &[
                "PORT: 2 citations cover line 50012 (narrowest first): 0 comments give the number, \
                 1 comment gives a range around it, 1 row of the port's data names it",
                "inside the cited range 50010-50017 at crates/app/src/save.rs:1: //! `SAVE` \
                 (50010-50017): writes the file.",
                "table row at crates/gui/src/tables/win.rs:4: ControlSpec Label  (function BUILD)  \
                 !! line 50012 is in SAVE, the row says BUILD (50004-50009)",
                "DOCS: 0 lines hold 50012, 1 holds a range around it",
                "inside the range 50010-50017 at docs/DIFFERENCES.md:1: - `SAVE` 50010-50017 \
                 differs.",
            ],
        );
        lines_in(
            &said("50011"),
            &[
                "PORT: 2 citations cover line 50011 (narrowest first): 1 comment gives the number, \
                 1 comment gives a range around it, 0 rows of the port's data name it",
                "cited as 50011 at crates/app/src/save.rs:3: // 50011: only when asked",
                "inside the cited range 50010-50017 at crates/app/src/save.rs:1: //! `SAVE` \
                 (50010-50017): writes the file.",
            ],
        );
        lines_in(
            &said("50013"),
            &[
                "DOCS: 1 line holds 50013, 1 holds a range around it",
                "docs/DIFFERENCES.md:2: - see 50013 too, and 50020\u{2013}50022.",
            ],
        );
        // Nothing covers the line: the block it stands in, when the line
        // that opens the block is cited, and the cited lines next to it.
        lines_in(
            &said("50026"),
            &[
                "PORT: 0 citations cover line 50026: no comment gives the number or a range \
                 around it, and no row of the port's data names it",
                "it stands under 50024 `If Not FileExists(\"mods\") Then` (block 50024-50027), and \
                 that line is cited: crates/app/src/start.rs:2 [50024]",
                "the nearest cited lines in START:",
                "50024 (2 lines above): crates/app/src/start.rs:2 [50024]",
                "50029 (3 lines below): crates/app/src/start.rs:5 [50029]",
                "DOCS: 0 lines hold 50026, 0 hold a range around it",
            ],
        );
        lines_in(
            &said("50021"),
            &[
                "no line in NEVER is cited at all",
                "DOCS: 0 lines hold 50021, 1 holds a range around it",
                "inside the range 50020-50022 at docs/DIFFERENCES.md:2: - see 50013 too, and \
                 50020\u{2013}50022.",
            ],
        );
        lines_in(
            &said("50003"),
            &[
                "the nearest cited lines within 200 lines:",
                "50005 (2 lines below): crates/gui/src/tables/win.rs:6 [table row]",
            ],
        );
        // A name: what points at its lines, then what only names it, as
        // the original writes it. `help` in small letters is a plain word.
        lines_in(
            &said("SAVE"),
            &[
                "PORT: 2 citations point into 50010-50017, 1 row of the port's data names it; ~1 \
                 more line names it without a line number",
                "crates/app/src/save.rs:1: //! `SAVE` (50010-50017): writes the file.",
                "crates/app/src/save.rs:3: // 50011: only when asked",
                "~ crates/app/src/save.rs:4: let name = \"SAVE\"; // the name alone, in a text",
                "crates/gui/src/tables/win.rs:4: ControlSpec { instance: \"I3\", line: 50012, \
                 function: \"BUILD\", kind: Kind::Label, var: \"\", text_en: \"\", init...",
                "DOCS: 1 line holds the name as the original writes it, 1 more gives a line \
                 number of it without the name",
                "docs/DIFFERENCES.md:1: - `SAVE` 50010-50017 differs.",
                "docs/DIFFERENCES.md:2: [50013] - see 50013 too, and 50020\u{2013}50022.",
            ],
        );
        let out = said("help");
        lines_in(
            &out,
            &[
                "PORT: 0 citations point into 50018-50019, 0 rows of the port's data name it; ~1 \
                 more line names it without a line number",
                "~ crates/app/src/save.rs:6: // as BUILD does; see the HELP page",
                "not counted: 1 more line holds the word in small or mixed letters, or in the \
                 code itself - a plain word there, mostly (`where help` lists them)",
            ],
        );
        // A control variable: the row of the table that holds it.
        lines_in(
            &said("$BTGONE"),
            &[
                "PORT: 0 citations point into 50007, 1 row of the port's data names it; ~0 more \
                 lines name it without a line number",
                "crates/gui/src/tables/win.rs:3: ControlSpec { instance: \"I2\", line: 50007, \
                 function: \"BUILD\", kind: Kind::Button, var: \"$BTGONE\", text_en: ...",
            ],
        );
        let mut out = String::new();
        about(&cx, "SAVE", true, &mut out);
        assert!(!out.contains('~'), "{out}");
        assert!(
            out.contains(
                "PORT: 2 citations point into 50010-50017, 1 row of the port's data names it\n"
            ),
            "{out}"
        );
    }

    #[test]
    fn port_lists_every_place_that_points_into_a_function() {
        let cx = ported();
        let mut out = String::new();
        port_func(&cx, "save", false, &mut out);
        lines_in(
            &out,
            &[
                "PORT of SAVE (50010-50017, 8 lines): 2 comments cite its lines in 1 file, 1 table \
                 row names a line of it; 8 of its lines are pointed at",
                "crates/app: 2 citations in 1 file",
                "src/save.rs:1  [50010-50017]  //! `SAVE` (50010-50017): writes the file.",
                "src/save.rs:3  [50011]        // 50011: only when asked",
                "TABLE ROWS (a line number in the port's data, `line: N`): 1",
                "crates/gui/src/tables/win.rs:4  [50012]  ControlSpec Label  (function BUILD)  !! \
                 line 50012 is in SAVE, the row says BUILD (50004-50009)",
                "BY NAME ONLY (~): 1 place holds the name where no line number points into the \
                 function",
                "~ crates/app/src/save.rs:4: let name = \"SAVE\"; // the name alone, in a text",
                "NOT CITED: none - every line of the function is pointed at",
            ],
        );
        // Rows only; the line of a row that sets a control up counts too.
        let mut out = String::new();
        port_func(&cx, "BUILD", false, &mut out);
        lines_in(
            &out,
            &[
                "PORT of BUILD (50004-50009, 6 lines): 0 comments cite its lines in 0 files, 3 \
                 table rows name a line of it; 4 of its lines are pointed at",
                "crates/gui/src/tables/win.rs:2  [50006]  ControlSpec $BTSAVE Button \"Save\"  \
                 (function BUILD)",
                "crates/gui/src/tables/win.rs:3  [50007-50008]  ControlSpec $BTGONE Button \
                 \"Gone\"  (function BUILD)",
                "crates/gui/src/tables/win.rs:6  [50005]  WindowSpec \"Win\"  (function BUILD)",
                "BY NAME ONLY (~): 2 places hold the name where no line number points into the \
                 function",
                "~ crates/app/src/save.rs:6: // as BUILD does; see the HELP page",
                "NOT CITED: 2 lines of the function: 50004 50009   (`cover --func BUILD` shows \
                 their text)",
            ],
        );
        let mut out = String::new();
        port_func(&cx, "START", true, &mut out);
        assert!(!out.contains('~') && !out.contains("BY NAME"), "{out}");
        lines_in(
            &out,
            &[
                "crates/app: 2 citations in 1 file",
                "src/start.rs:2  [50024]  // 50024",
                "src/start.rs:5  [50029]  set(4); // 50029",
                "NOT CITED: 6 lines of the function: 50023 50025-50028 50030   (`cover --func \
                 START` shows their text)",
            ],
        );
        // The rows of the data, checked against the function they name.
        let mut out = String::new();
        cites(&cx, false, false, false, true, &mut out);
        lines_in(
            &out,
            &[
                "4 rows of the port's data name 5 lines of the original (`line: N`, \
                 `source_line: N`, `init_lines: &[..]` in a struct literal); 1 flagged",
                "1 more literal has a number that is no such line (made-up rows, as tests write \
                 them): left out.",
                "3        0  ControlSpec",
                "1        0  WindowSpec",
                "flagged:",
                "crates/gui/src/tables/win.rs:4: [50012] ControlSpec Label: line 50012 is in SAVE, \
                 the row says BUILD (50004-50009)",
            ],
        );
    }

    #[test]
    fn real_calls_of_a_built_in() {
        let cx = ctx(concat!(
            "Func _LIB()\n",
            "Run(\"a.exe\")\n",
            "EndFunc\n",
            "Func NRUN($X)\n",
            "Run($X)\n",
            "Return \"Run(1)\"\n",
            "EndFunc\n",
            "Func MAIN()\n",
            "NRUN(\"b.exe\")\n",
            "If $A Then Run(\"c.exe\")\n",
            "$O.Run(\"d.exe\")\n",
            "RunWait(\"e.exe\")\n",
            "Local $S = \"Run(\" & \"x\"\n",
            "SHOWFIRSTRUN()\n",
            "EndFunc\n",
            "Func SHOWFIRSTRUN()\n",
            "EndFunc\n",
        ));
        let mut out = String::new();
        callers(&cx, "run", &mut out);
        // 2, 5 and 10: not the method of 11, not the texts of 6 and 13,
        // not NRUN( and SHOWFIRSTRUN(.
        for want in [
            "Run is no function of the file: a built-in of AutoIt. 3 real calls: 2 in the \
             program's own code (from line 4), 1 in library code",
            "    2  _LIB                         Run(\"a.exe\")",
            "    5  NRUN                         Run($X)",
            "   10  MAIN                         If $A Then Run(\"c.exe\")",
            "functions of the file whose names hold the word (other functions, not counted \
             here): NRUN, SHOWFIRSTRUN",
        ] {
            assert!(out.contains(want), "missing `{want}` in:\n{out}");
        }
        assert!(!out.contains("   11  "), "{out}");
        let mut out = String::new();
        let names: Vec<String> = ["Run", "runwait", "NRUN", "ShellExecute"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        callers_count(&cx, &names, &mut out);
        let rows: Vec<&str> = out.lines().take(4).collect();
        assert_eq!(
            rows,
            [
                "Run              3 calls: 2 in own code, 1 in library code   (a built-in)",
                "RunWait          1 call:  1 in own code, 0 in library code   (a built-in)",
                "NRUN             1 call:  1 in own code, 0 in library code   (function 4-7)",
                "ShellExecute     0 calls: 0 in own code, 0 in library code   (no function of the \
                 file, and never called)",
            ]
        );
        // A name that is nothing at all.
        let mut out = String::new();
        callers(&cx, "NOPE", &mut out);
        assert!(
            out.starts_with("no function `NOPE` in the original."),
            "{out}"
        );
    }

    /// The known counts of started programs in the real original, and the
    /// lines the audit named.
    #[test]
    fn calls_and_writers_in_the_real_original() {
        let Some(cx) = crate::tests::real() else {
            return;
        };
        let names: Vec<String> = ["Run", "RunWait", "ShellExecute", "NRUN", "SHOWFIRSTRUN"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let mut out = String::new();
        callers_count(&cx, &names, &mut out);
        lines_in(
            &out,
            &[
                "Run              7 calls: 5 in own code, 2 in library code   (a built-in)",
                "RunWait          5 calls: 5 in own code, 0 in library code   (a built-in)",
                "ShellExecute    19 calls: 18 in own code, 1 in library code   (a built-in)",
                "NRUN             1 call:  1 in own code, 0 in library code   (function 38252-38254)",
                "SHOWFIRSTRUN     6 calls: 6 in own code, 0 in library code   (function 54998-55007)",
            ],
        );
        let mut out = String::new();
        callers(&cx, "Run", &mut out);
        lines_in(
            &out,
            &[
                "Run is no function of the file: a built-in of AutoIt. 7 real calls: 5 in the \
                 program's own code (from line 38141), 2 in library code",
            ],
        );
        for line in [43037, 43749, 43900, 58597, 76637] {
            assert!(out.contains(&format!("\n{line}  ")), "{line} in\n{out}");
        }
        // `where` counts lines that hold the text: more than the calls.
        let mut out = String::new();
        where_(&cx, "Run(", &mut out);
        assert!(out.starts_with("`Run(`: original 16 lines"), "{out}");
        assert!(
            out.contains(
                "also at the end of a longer name (here: NRUN(, SHOWFIRSTRUN() and inside a text. \
                 Real calls of Run: 7 (5 in own code, 2 in library code)"
            ),
            "{out}"
        );
        // 39820: the second declaration of the array, inside a function,
        // is a writer. 44735: the only declaration, inside a function.
        let out = said(&cx, "AGLVEX_DATA");
        lines_in(
            &out,
            &[
                "it stands in a function and gives a value or dimensions: it runs whenever the \
                 function does, and is counted among the writers too",
                "WRITERS: 195 lines in 34 places",
                "_GUILISTVIEWEX_CLOSE           39820 39826 39829",
            ],
        );
        let out = said(&cx, "RFSARRAY");
        lines_in(
            &out,
            &[
                "WRITERS: 6 lines in 1 place",
                "RECURSIVEFILESEARCH            44735 44750 44751 44755 44758 44763",
            ],
        );
    }

    #[test]
    fn a_global_line_in_a_function_is_a_writer() {
        let cx = ctx(concat!(
            "Global $G_DATA[1][3] =[[0, 0, 0]]\n",
            "Global $G_PLAIN = 1\n",
            "Func RESET()\n",
            "Global $G_DATA[1][UBound($G_DATA, 2)] =[[0, 0, 0]]\n",
            "Global $G_PLAIN\n",
            "Global $G_LATE[5]\n",
            "Dim $G_PLAIN\n",
            "EndFunc\n",
            "Func USE()\n",
            "Return $G_DATA[0][0] + $G_PLAIN + $G_LATE[0]\n",
            "EndFunc\n",
        ));
        // Line 4 makes the array anew each time RESET runs: the second
        // declaration, and a writer. What stands in its brackets is read.
        let out = said(&cx, "G_DATA");
        for want in [
            "  declared 1 in <top level>: Global $G_DATA[1][3] =[[0, 0, 0]]",
            "  declared 4 in RESET: Global $G_DATA[1][UBound($G_DATA, 2)] =[[0, 0, 0]]",
            "      it stands in a function and gives a value or dimensions: it runs whenever the \
             function does, and is counted among the writers too",
            "WRITERS: 1 line in 1 place",
            "  RESET                          4",
            "READERS: 2 lines in 2 places",
        ] {
            assert!(out.contains(want), "missing `{want}` in:\n{out}");
        }
        // The only declaration, in a function, with dimensions: a writer.
        let out = said(&cx, "G_LATE");
        assert!(
            out.contains("  declared 6 in RESET: Global $G_LATE[5]"),
            "{out}"
        );
        assert!(out.contains("WRITERS: 1 line in 1 place"), "{out}");
        // A declaring word without a value and without dimensions changes
        // nothing: lines 5 and 7 are no writers.
        let out = said(&cx, "G_PLAIN");
        assert!(
            out.contains("  declared 5 in RESET: Global $G_PLAIN"),
            "{out}"
        );
        assert!(out.contains("WRITERS: 0 lines in 0 places"), "{out}");
        assert!(!out.contains("it stands in a function"), "{out}");
        // `dump globals` counts with the same code: writer lines, reader
        // lines, and how many of the writer lines assign themselves.
        let mut dump = String::new();
        crate::dump::dump(&cx, "globals", &mut dump).unwrap();
        let rows: Vec<&str> = dump.lines().collect();
        assert_eq!(
            rows,
            [
                "$G_DATA\t1\tglobal\t1\t2\t\t0\t1",
                "$G_LATE\t6\tglobal\t1\t1\t\t0\t1",
                "$G_PLAIN\t2\tglobal\t0\t1\t\t0\t0",
            ]
        );
    }

    #[test]
    fn global_says_the_value_of_a_constant() {
        let cx = ctx(concat!(
            "Enum $E_A, $E_B, $E_C\n",
            "Global Enum Step *2 $F_A, $F_B, $F_C\n",
            "Global Enum $H_A = 5, $H_B, $H_C = 20, $H_D\n",
            "Global Const $C_CLOSE = + -3, $C_NAME = \"abc\"\n",
            "Global $PLAIN = \"1400000000\", $LATER = 1, $ASSETS = 0\n",
            "Func USE()\n",
            "Local $ASSETS = $E_B\n",
            "$LATER = $PLAIN & $C_NAME\n",
            "EndFunc\n",
            "Func OTHER($ASSETS)\n",
            "Return $ASSETS\n",
            "EndFunc\n",
        ));
        let out = said(&cx, "E_B");
        assert!(
            out.contains(
                "  Enum member, declared 1, value 1 (position 2 of 3 in: Enum $E_A, $E_B, $E_C)"
            ),
            "{out}"
        );
        assert!(out.contains("WRITERS: 0 lines in 0 places"), "{out}");
        assert!(out.contains("READERS: 1 line in 1 place"), "{out}");
        // `Step *2` starts at 1 and doubles.
        assert!(said(&cx, "F_A").contains("value 1 (position 1 of 3"));
        assert!(said(&cx, "F_C").contains("value 4 (position 3 of 3"));
        // A member with `= value` starts anew from there.
        assert!(said(&cx, "H_B").contains("value 6 (position 2 of 4"));
        assert!(said(&cx, "H_D").contains("value 21 (position 4 of 4"));
        let out = said(&cx, "C_CLOSE");
        assert!(out.contains("  value: -3  (a constant)"), "{out}");
        assert!(said(&cx, "C_NAME").contains("  value: \"abc\"  (a constant)"));
        let out = said(&cx, "PLAIN");
        assert!(
            out.contains("  value: \"1400000000\"  (no line writes it again)"),
            "{out}"
        );
        // Written again: no constant.
        assert!(!said(&cx, "LATER").contains("value:"));
        // Every use of the name is a local of the same name.
        let out = said(&cx, "ASSETS");
        for want in [
            "  declared 5 in <top level>: Global $PLAIN",
            "  value: 0  (no line writes it again)",
            "WRITERS: 0 lines in 0 places",
            "READERS: 0 lines in 0 places",
            "every use of the name is a local: it is used in 2 functions, in all of them as their own Local or parameter (USE, OTHER)",
        ] {
            assert!(out.contains(want), "missing `{want}` in:\n{out}");
        }
        // `about` counts the same way.
        let mut out = String::new();
        about(&cx, "E_B", false, &mut out);
        assert!(
            out.contains("  written: 0 lines in 0 places; read: 1 line in 1 place"),
            "{out}"
        );
    }

    #[test]
    fn writes_table() {
        let cx = ctx(concat!(
            "Func SAVE($F, $GUID)\n",
            "FileWriteLine($F, \"<ModOp Type=\"\"add\"\" GUID='\" & $GUID & \"' Path=\"\"/Values/Building\"\">\")\n",
            "FileWriteLine($F, \"<ModOps>\")\n",
            "If StringInStr($L, \"<ModOp \") Then Return\n",
            "If StringLeft($L, 6) = \"<ModOp\" Then Return\n",
            "If $GUID > 5 Then\n",
            "Local $ARRATTR[2] =[\"Type\", \"GUID\"]\n",
            "Local $ARRVALS[2] =[\"Add\", \"100\"]\n",
            "Else\n",
            "Local $ARRATTR[2] =[\"Type\", \"GUID\"]\n",
            "Local $ARRVALS[2] =[\"add\", $GUID]\n",
            "EndIf\n",
            "_XMLCREATECHILDWATTR(\"//ModOps\", \"ModOp\", $ARRATTR, $ARRVALS)\n",
            "_XMLSETATTRIB(\"//ModOp[1]\", \"Type\", \"addnextSibling\")\n",
            "EndFunc\n",
        ));
        let mut out = String::new();
        writes(&cx, None, &mut out);
        let lines: Vec<&str> = out.lines().collect();
        assert!(
            lines[0].starts_with(
                "3 ModOp writes in 1 functions: 1 as text (\"<ModOp ...\" in a string), \
                 1 as a node (_XMLCREATECHILDWATTR), 1 changes of an attribute"
            ),
            "{out}"
        );
        let row = |n: usize| lines[n].split_whitespace().collect::<Vec<_>>().join(" ");
        assert_eq!(
            row(3),
            "2 SAVE FileWriteLine add variable literal GUID={$GUID} Path=/Values/Building"
        );
        assert_eq!(
            row(4),
            "13 SAVE _XMLCREATECHILDWATTR Add literal - GUID=100 (Type at 8; way 1 of 2)"
        );
        assert_eq!(
            row(5),
            "13 SAVE _XMLCREATECHILDWATTR add variable - GUID={$GUID} (Type at 11; way 2 of 2)"
        );
        assert_eq!(row(6), "14 SAVE _XMLSETATTRIB addnextSibling - -");
        // Each write once for each spelling: line 13 is one write, two spellings.
        assert_eq!(
            (8..12).map(row).collect::<Vec<_>>(),
            [
                "1 Add",
                "2 add",
                "1 addnextSibling",
                "left out, 2 lines only look for <ModOp (StringInStr, StringLeft ... = \"<ModOp\"): 4 5"
            ]
        );
    }

    #[test]
    fn outline_says_which_modop_a_line_writes() {
        let cx = ctx(concat!(
            "Func SAVE($GUID)\n",
            "Local $ARRATTR[3] =[\"Type\", \"GUID\", \"Path\"]\n",
            "Local $ARRVALS[3] =[\"add\", $GUID, \"/Values/Menu\"]\n",
            "_XMLCREATECHILDWATTR(\"//ModOps\", \"ModOp\", $ARRATTR, $ARRVALS)\n",
            "_XMLSETATTRIB(\"//ModOp[1]\", \"GUID\", \"130248\")\n",
            "_XMLDELETEATTR(\"//ModOp[1]\", \"Path\")\n",
            "If StringInStr($GUID, \"<ModOp \") Then Return\n",
            "EndFunc\n",
        ));
        let mut out = String::new();
        func(&cx, "SAVE", false, &mut out);
        let tags: Vec<&str> = out
            .lines()
            .filter_map(|l| l.rsplit_once("  [").map(|(_, t)| t.trim_end_matches(']')))
            .collect();
        assert_eq!(
            tags,
            [
                "8 lines",
                "modop Type=add GUID={$GUID} Path=/Values/Menu",
                "modop: sets GUID=130248",
                "modop: deletes the attribute Path",
                "looks for <ModOp",
            ],
            "{out}"
        );
    }

    #[test]
    fn outline_tags() {
        let ix = Index::parse(concat!(
            "Global $G_DONE\n",
            "Func MAIN($F)\n",
            "Local $H = FileOpen($F, 2)\n",
            "$G_DONE = HELPER($H) + MsgBox(4, \"t\", \"q\")\n",
            "$BTN = GUICtrlCreateButton(\"ok\", 1, 2)\n",
            "GUICtrlSetOnEvent($BTN, \"HELPER\")\n",
            "$H = StringLen($F)\n",
            "EndFunc\n",
            "Func HELPER($H)\n",
            "EndFunc\n",
        ));
        let tags: Vec<_> = ix
            .stmts
            .iter()
            .map(|s| (s.line, events(&ix, s).join(",")))
            .collect();
        assert_eq!(tags[2], (3, "file".to_string()));
        assert_eq!(tags[3], (4, "call,ask,set $G_DONE".to_string()));
        assert_eq!(tags[4], (5, "gui".to_string()));
        assert_eq!(tags[5], (6, "on HELPER".to_string()));
        assert_eq!(tags[6], (7, String::new()));
    }
}
