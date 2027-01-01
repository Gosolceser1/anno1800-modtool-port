//! The commands. Each writes plain text into `out`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use crate::au3::{
    CallKind, Decl, Func, Index, K, Stmt, VarRef, enum_line, is_gui_create, item_end, show_number,
    signed_number, skip_index, text_of, writes_of,
};
use crate::flow::{ByRefDoes, Facts, HandOver, ParamWrite, block_effect};
use crate::modops::{self, ModOpRow, Trouble, kind_of};
use crate::port::SrcFile;
use crate::{Ctx, clip, find_ci, has_word_ci};

fn need_func<'a>(cx: &'a Ctx, name: &str, out: &mut String) -> Option<(u32, &'a Func)> {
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

fn lines_list(lines: &[u32], max: usize) -> String {
    let mut s: Vec<String> = lines.iter().take(max).map(u32::to_string).collect();
    if lines.len() > max {
        s.push(format!("+{} more", lines.len() - max));
    }
    s.join(" ")
}

fn more(out: &mut String, shown: usize, total: usize) {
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

pub fn about(cx: &Ctx, word: &str, out: &mut String) {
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
    let mut hits: BTreeSet<(u32, u32)> = BTreeSet::new();
    let named = mentions(rs, name);
    for (f, l, _) in &named {
        hits.insert((*f, *l));
    }
    let mut citing = 0;
    for c in cx.cites() {
        if c.usable(ix) && ranges.iter().any(|(a, b)| c.raw.a <= *b && c.raw.b >= *a) {
            citing += 1;
            hits.insert((c.file, c.line));
        }
    }
    w!(
        out,
        "PORT: {} Rust lines ({} name it, {citing} citations point into {})",
        hits.len(),
        named.len(),
        ranges
            .iter()
            .map(|(a, b)| if a == b {
                a.to_string()
            } else {
                format!("{a}-{b}")
            })
            .collect::<Vec<_>>()
            .join(", ")
    );
    let max = cx.max.unwrap_or(15);
    for (f, l) in hits.iter().take(max) {
        let file = &rs[*f as usize];
        let text = file.text.lines().nth(*l as usize - 1).unwrap_or("");
        w!(out, "  {}:{l}: {}", file.rel, clip(text, 110));
    }
    more(out, max.min(hits.len()), hits.len());

    let docs = cx.docs();
    let dh = mentions(docs, name);
    w!(out, "DOCS: {} lines", dh.len());
    print_hits(out, docs, &dh, cx.max.unwrap_or(10));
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
    w!(
        out,
        "PORT: {} citations cover line {n} (narrowest first)",
        hits.len()
    );
    let max = cx.max.unwrap_or(15);
    for c in hits.iter().take(max) {
        let file = &rs[c.file as usize];
        let text = file.text.lines().nth(c.line as usize - 1).unwrap_or("");
        w!(
            out,
            "  {}:{}: [{}] {}",
            file.rel,
            c.line,
            c.label(),
            clip(text, 100)
        );
    }
    more(out, max.min(hits.len()), hits.len());
    let docs = cx.docs();
    let dh = mentions(docs, &n.to_string());
    w!(out, "DOCS: {} lines hold {n}", dh.len());
    print_hits(out, docs, &dh, cx.max.unwrap_or(10));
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

pub fn callers(cx: &Ctx, name: &str, out: &mut String) {
    let ix = &cx.ix;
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
    let mut own: Vec<(u32, Vec<u32>, bool)> = Vec::new();
    let mut lib: BTreeMap<&str, usize> = BTreeMap::new();
    for c in ix.calls.iter().filter(|c| c.caller == Some(fi)) {
        if !ix.is_own(c.callee) {
            *lib.entry(&ix.funcs[c.callee as usize].name).or_default() += 1;
            continue;
        }
        let by_name = c.kind != CallKind::Call;
        match own.iter_mut().find(|o| o.0 == c.callee && o.2 == by_name) {
            Some(o) => o.1.push(c.line),
            None => own.push((c.callee, vec![c.line], by_name)),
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
    for (callee, lines, by_name) in &own {
        let g = &ix.funcs[*callee as usize];
        let how = if *by_name { "  by name" } else { "" };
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
        } else if r.write {
            add(&mut t.writers, r.func, r.line);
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

pub fn cover(cx: &Ctx, uncited: bool, one: Option<&str>, out: &mut String) {
    let ix = &cx.ix;
    let mut cited = vec![false; ix.lines.len() + 1];
    let mut sites = vec![0u32; ix.funcs.len()];
    for c in cx.cites().iter().filter(|c| c.usable(ix)) {
        let mut last = None;
        for l in c.raw.a..=c.raw.b {
            cited[l as usize] = true;
            let f = ix.func_at(l);
            if f.is_some() && f != last {
                sites[f.unwrap_or(0) as usize] += 1;
                last = f;
            }
        }
    }
    let note = "\"cited\" = a comment in the Rust sources points at the line. It does NOT mean the line is ported, or ported correctly.";
    if let Some(name) = one {
        let Some((fi, f)) = need_func(cx, name, out) else {
            return;
        };
        let n = (f.start..=f.end).filter(|l| cited[*l as usize]).count();
        w!(
            out,
            "{} ({}-{}): {} lines, {n} cited, {} citing places",
            f.name,
            f.start,
            f.end,
            f.len(),
            sites[fi as usize]
        );
        w!(out, "{note}");
        w!(
            out,
            "lines no comment points at:{}",
            if n as u32 == f.len() { " none" } else { "" }
        );
        let mut l = f.start;
        while l <= f.end {
            if cited[l as usize] {
                l += 1;
                continue;
            }
            let from = l;
            while l <= f.end && !cited[l as usize] {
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
    let own: Vec<(usize, &Func)> = ix
        .funcs
        .iter()
        .enumerate()
        .filter(|(i, _)| ix.is_own(*i as u32))
        .collect();
    let count = |f: &Func| (f.start..=f.end).filter(|l| cited[*l as usize]).count() as u32;
    let total: u32 = own.iter().map(|(_, f)| f.len()).sum();
    let total_cited: u32 = own.iter().map(|(_, f)| count(f)).sum();
    let never: Vec<&(usize, &Func)> = own.iter().filter(|(_, f)| count(f) == 0).collect();
    let never_lines: u32 = never.iter().map(|(_, f)| f.len()).sum();
    let top_level = (ix.own_from..=ix.last_line())
        .filter(|l| ix.func_at(*l).is_none())
        .count();
    let top_cited = (ix.own_from..=ix.last_line())
        .filter(|l| ix.func_at(*l).is_none() && cited[*l as usize])
        .count();
    w!(
        out,
        "COVERAGE of the original's own code (lines {}-{}) by citations in Rust comments",
        ix.own_from,
        ix.last_line()
    );
    w!(out, "{note}");
    w!(
        out,
        "functions {}   lines in functions {total}   cited lines {total_cited} ({:.1}%)   never cited: {} functions, {never_lines} lines",
        own.len(),
        100.0 * f64::from(total_cited) / f64::from(total.max(1)),
        never.len()
    );
    w!(
        out,
        "top level (globals, start-up): {top_level} lines, {top_cited} cited   citations read: {} in {} files",
        cx.cites().len(),
        cx.rs().len()
    );
    if uncited {
        let mut list = never;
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
        w!(out, "{:>5}  {:<11}  name", "lines", "range");
        let max = cx.max.unwrap_or(list.len());
        for (_, f) in list.iter().take(max) {
            w!(
                out,
                "{:>5}  {:>5}-{:<5}  {}",
                f.len(),
                f.start,
                f.end,
                f.name
            );
        }
        more(out, max.min(list.len()), list.len());
        return;
    }
    w!(
        out,
        "{:<11}  {:>5} {:>5} {:>4} {:>5}  name",
        "range",
        "lines",
        "cited",
        "%",
        "sites"
    );
    for (i, f) in &own {
        let c = count(f);
        w!(
            out,
            "{:>5}-{:<5}  {:>5} {:>5} {:>4.0} {:>5}  {}",
            f.start,
            f.end,
            f.len(),
            c,
            100.0 * f64::from(c) / f64::from(f.len()),
            sites[*i],
            f.name
        );
    }
}

// ---------------------------------------------------------------- cites

pub fn cites(cx: &Ctx, bad: bool, all: bool, skipped: bool, out: &mut String) {
    let ix = &cx.ix;
    let rs = cx.rs();
    let cites = cx.cites();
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

    use crate::tests::ctx;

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
        about(&cx, "E_B", &mut out);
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
