//! Where the original writes mod XML. It does so in three ways:
//!
//! 1. as text: a string literal holding `<ModOp ...>`, written with
//!    `FileWriteLine` or put into a variable that is written later;
//! 2. `_XMLCREATECHILDWATTR(path, "ModOp", $names, $values)`: a new node
//!    whose attributes stand in two arrays that the lines before fill;
//! 3. `_XMLSETATTRIB(path, "Type", value)` and `_XMLDELETEATTR(path, name)`
//!    on a path that names a ModOp.
//!
//! For the second way the arrays have to be followed through the function:
//! they are filled in one line, changed element by element in others, or
//! filled differently in the branches of an `If`. Each way a call can be
//! reached with gives one row.

use std::collections::{BTreeMap, BTreeSet};

use crate::au3::{Decl, Func, Index, K, Stmt, Tok, tokenize, unquote, writes_of};
use crate::find_ci;

/// One `<ModOp ...>` the original writes, or one attribute it sets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModOpRow {
    /// Where it is written: the line of the text, or of the call.
    pub line: u32,
    /// What writes it: `FileWriteLine`, `$LINE =`, `_XMLCREATECHILDWATTR` ...
    pub via: String,
    /// The Type as written, `-` when the statement gives none.
    pub type_: String,
    /// Where the text of the Type stands; for arrays a line before the call.
    pub type_line: u32,
    /// GUID and Path as written; `{...}` stands for what is not a literal.
    pub guid: Option<String>,
    pub path: Option<String>,
    pub note: String,
    /// Which write of its statement this is: rows with the same line and
    /// slot are the ways one write can be reached with.
    pub slot: u32,
    /// The call is there, but the library makes no node on this way.
    pub dropped: bool,
}

/// `literal`, `variable`, `mixed`, or `-` when there is none.
pub fn kind_of(value: Option<&str>) -> &'static str {
    match value {
        None => "-",
        Some(v) if !v.contains('{') => "literal",
        Some(v) if v.starts_with('{') && v.ends_with('}') && v.matches('{').count() == 1 => {
            "variable"
        }
        Some(_) => "mixed",
    }
}

/// Where `<ModOp` opens a tag in `s` (`<ModOps>` is another tag).
pub fn find_modop(s: &str) -> Option<usize> {
    let mut from = 0;
    while let Some(p) = find_ci(&s[from..], "<ModOp") {
        let at = from + p;
        if !s
            .as_bytes()
            .get(at + 6)
            .is_some_and(u8::is_ascii_alphanumeric)
        {
            return Some(at);
        }
        from = at + 6;
    }
    None
}

/// Does the statement write a ModOp in one of the three ways?
pub fn is_write(st: &Stmt) -> bool {
    let n = st.toks.len();
    (0..n).any(|i| match st.toks[i].k {
        K::Str => find_modop(st.t(i)).is_some(),
        K::Ident if st.is_op(i + 1, "(") => node_call(st, i).is_some(),
        _ => false,
    })
}

/// The text of an expression, where `{...}` stands for every part that is
/// not a string literal: `"a" & $B & "c"` gives `a{$B}c`. A string inside
/// brackets, as in `FOO("x")`, belongs to the part that is not literal.
pub fn template(text: &str, toks: &[Tok]) -> String {
    let mut out = String::new();
    let mut run: Option<(usize, usize)> = None;
    let mut depth = 0i32;
    let flush = |run: &mut Option<(usize, usize)>, out: &mut String| {
        if let Some((s, e)) = run.take() {
            let part = text[s..e].trim_matches(|c: char| c == '&' || c.is_whitespace());
            if is_decimal(part) {
                // A number written without quotes is a literal too.
                out.push_str(part);
            } else if !part.is_empty() {
                out.push('{');
                out.push_str(part);
                out.push('}');
            }
        }
    };
    for t in toks {
        let piece = &text[t.s as usize..t.e as usize];
        if t.k == K::Str && depth == 0 {
            flush(&mut run, &mut out);
            out.push_str(&unquote(piece));
            continue;
        }
        if t.k == K::Op {
            match piece {
                "(" | "[" => depth += 1,
                ")" | "]" => depth -= 1,
                _ => {}
            }
        }
        run = Some((run.map_or(t.s as usize, |r| r.0), t.e as usize));
    }
    flush(&mut run, &mut out);
    out
}

/// [`template`] of an expression given as text.
fn template_of_text(expr: &str) -> String {
    let (toks, cut) = tokenize(expr);
    template(&expr[..cut], &toks)
}

/// The attributes of the tag a template starts with, in the order
/// written: `<ModOp Type="add" Path='/a'>` gives Type and Path. A name
/// inside a value, as in `Path="//Item[Type='x']"`, is no attribute.
pub fn attrs(tag: &str) -> Vec<(&str, &str)> {
    let b = tag.as_bytes();
    let name_char = |c: u8| c.is_ascii_alphanumeric() || matches!(c, b'_' | b':' | b'-');
    let mut out = Vec::new();
    // Past `<` and the name of the tag.
    let mut i = usize::from(b.first() == Some(&b'<'));
    while i < b.len() && name_char(b[i]) {
        i += 1;
    }
    loop {
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        let start = i;
        while i < b.len() && name_char(b[i]) {
            i += 1;
        }
        if i == start || b.get(i) != Some(&b'=') {
            return out;
        }
        let name = &tag[start..i];
        i += 1;
        // The value: to the closing quote, or to the next blank when the
        // quotes are not part of the literal text. A quote or a blank
        // inside `{...}` does not end it.
        let quote = b.get(i).copied().filter(|c| matches!(c, b'"' | b'\''));
        if quote.is_some() {
            i += 1;
        }
        let from = i;
        let mut depth = 0i32;
        while i < b.len() {
            match b[i] {
                b'{' => depth += 1,
                b'}' => depth -= 1,
                c if depth == 0 && Some(c) == quote => break,
                c if depth == 0 && quote.is_none() && (c == b'>' || c.is_ascii_whitespace()) => {
                    break;
                }
                _ => {}
            }
            i += 1;
        }
        out.push((name, &tag[from..i]));
        if quote.is_some() && i < b.len() {
            i += 1;
        }
    }
}

/// The value of one attribute of the tag, the name compared without case.
pub fn attr(tag: &str, name: &str) -> Option<String> {
    attrs(tag)
        .into_iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.to_string())
}

/// Does a path end at a ModOp node, as `//ModOp[1]` and
/// `/ModOps/ModOp[last()]` do, and `//ModOp[1]/Asset` does not?
fn ends_at_modop(path: &str) -> bool {
    let mut depth = 0i32;
    let mut step = 0;
    for (i, c) in path.char_indices() {
        match c {
            '[' | '{' => depth += 1,
            ']' | '}' => depth -= 1,
            '/' if depth == 0 => step = i + 1,
            _ => {}
        }
    }
    let last = &path.as_bytes()[step..];
    last.len() >= 5
        && last[..5].eq_ignore_ascii_case(b"ModOp")
        && !last.get(5).is_some_and(u8::is_ascii_alphanumeric)
}

/// The name of the call that the token `at` stands in.
fn enclosing(st: &Stmt, at: usize) -> Option<usize> {
    let mut stack: Vec<Option<usize>> = Vec::new();
    for i in 0..at {
        if st.is_op(i, "(") {
            stack.push((i > 0 && st.toks[i - 1].k == K::Ident).then(|| i - 1));
        } else if st.is_op(i, ")") {
            stack.pop();
        }
    }
    stack.iter().rev().find_map(|p| *p)
}

/// The rows of the string literals of one statement (the first way).
pub fn text_rows(st: &Stmt) -> Vec<ModOpRow> {
    let n = st.toks.len();
    let Some(first) = (0..n).find(|&i| st.toks[i].k == K::Str && find_modop(st.t(i)).is_some())
    else {
        return Vec::new();
    };
    // What takes the text: the call it stands in, else `$VAR =` or
    // `$VAR &=`, else `Return`. `-`: nothing takes it, it is compared.
    let mut via = enclosing(st, first).map(|p| st.t(p).to_string());
    if via.is_none()
        && let Some(&(p, _)) = writes_of(st).iter().rev().find(|w| w.0 < first)
    {
        let op = (p + 1..first).find(|&j| st.toks[j].k == K::Op && ["=", "&="].contains(&st.t(j)));
        via = op.map(|j| format!("{} {}", st.t(p), st.t(j)));
    }
    if via.is_none() && st.head() == "RETURN" {
        via = Some("Return".into());
    }
    let via = via.unwrap_or_else(|| "-".into());
    // The expression from that string on: to the end of the argument or of
    // the statement.
    let mut end = n;
    let mut depth = 0i32;
    for i in first..n {
        if st.toks[i].k != K::Op {
            continue;
        }
        match st.t(i) {
            "(" | "[" => depth += 1,
            ")" | "]" => depth -= 1,
            "," if depth == 0 => depth = -1,
            _ => {}
        }
        if depth < 0 {
            end = i;
            break;
        }
    }
    let whole = template(&st.text, &st.toks[first..end]);
    let mut rows = Vec::new();
    let mut from = 0;
    while let Some(p) = find_modop(&whole[from..]) {
        let start = from + p;
        let next = find_modop(&whole[start + 6..]).map_or(whole.len(), |q| start + 6 + q);
        let one = &whole[start..next];
        rows.push(ModOpRow {
            line: st.line,
            via: via.clone(),
            type_: attr(one, "Type").unwrap_or_else(|| "-".into()),
            type_line: st.line,
            guid: attr(one, "GUID"),
            path: attr(one, "Path"),
            note: String::new(),
            slot: 0,
            dropped: false,
        });
        from = next;
    }
    rows
}

/// A call of the XML library that makes or changes a ModOp node.
enum NodeCall {
    /// `_XMLCREATECHILDWATTR(path, "ModOp", $names, $values)`
    Create { names: String, values: String },
    /// `_XMLSETATTRIB(path, "name", value)` on a ModOp path
    Set { name: String, value: String },
    /// `_XMLDELETEATTR(path, "name")` on a ModOp path
    Delete { name: String },
}

fn literal(arg: &str) -> Option<String> {
    let arg = arg.trim();
    let q = arg.chars().next().filter(|c| *c == '"' || *c == '\'')?;
    // One literal and nothing after it.
    let (toks, _) = tokenize(arg);
    (toks.len() == 1 && arg.ends_with(q)).then(|| unquote(arg))
}

fn var_name(arg: &str) -> Option<String> {
    let arg = arg.trim();
    let name = arg.strip_prefix('$')?;
    (!name.is_empty() && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'))
        .then(|| name.to_ascii_uppercase())
}

fn node_call(st: &Stmt, at: usize) -> Option<NodeCall> {
    let name = st.t(at).to_ascii_uppercase();
    if !matches!(
        name.as_str(),
        "_XMLCREATECHILDWATTR" | "_XMLSETATTRIB" | "_XMLDELETEATTR"
    ) {
        return None;
    }
    let args = Index::call_args(st, at);
    let lit = |i: usize| args.get(i).and_then(|a| literal(a));
    match name.as_str() {
        "_XMLCREATECHILDWATTR" => {
            if !lit(1)?.eq_ignore_ascii_case("ModOp") {
                return None;
            }
            Some(NodeCall::Create {
                names: var_name(args.get(2)?)?,
                values: var_name(args.get(3)?)?,
            })
        }
        _ => {
            if !ends_at_modop(&template_of_text(args.first()?)) {
                return None;
            }
            let attr = lit(1)?;
            if name == "_XMLDELETEATTR" {
                Some(NodeCall::Delete { name: attr })
            } else {
                Some(NodeCall::Set {
                    name: attr,
                    value: template_of_text(args.get(2).map_or("\"\"", String::as_str)),
                })
            }
        }
    }
}

// ------------------------------------------------- following the arrays

/// A text that a variable or an array element holds, and the line that
/// put it there.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Val {
    text: String,
    line: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Held {
    Scalar(Val),
    /// `None`: an element nothing was put into.
    Array(Vec<Option<Val>>),
    Unknown,
}

/// What the followed variables hold on one way through the function.
type State = BTreeMap<String, Held>;

/// What a statement does to a followed variable.
#[derive(Debug)]
enum Effect {
    Set(String, Held),
    SetElem(String, usize, Val),
}

/// More ways through a function than this are not told apart.
const MAX_WAYS: usize = 32;

fn is_decimal(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit())
}

/// The effects of one statement on the followed variables.
fn effects(st: &Stmt, followed: &BTreeSet<String>) -> Vec<Effect> {
    let mut out = Vec::new();
    let n = st.toks.len();
    let ws = writes_of(st);
    for (k, &(p, decl)) in ws.iter().enumerate() {
        let name = st.t(p)[1..].to_ascii_uppercase();
        if !followed.contains(&name) {
            continue;
        }
        let forget = |out: &mut Vec<Effect>| out.push(Effect::Set(name.clone(), Held::Unknown));
        let redim = (0..p).any(|i| st.is(i, K::Ident, "REDIM"));
        if redim || (p > 0 && st.is(p - 1, K::Ident, "FOR")) {
            forget(&mut out);
            continue;
        }
        // This declarator ends before the comma of the next one.
        let end = ws.get(k + 1).map_or(n, |&(q, _)| q - 1);
        let mut j = p + 1;
        let mut dims: Vec<(usize, usize)> = Vec::new();
        while j < end && st.is_op(j, "[") {
            let open = j;
            let mut depth = 0;
            while j < end {
                if st.is_op(j, "[") {
                    depth += 1;
                } else if st.is_op(j, "]") {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                j += 1;
            }
            dims.push((open + 1, j));
            j += 1;
        }
        let one_index = |dims: &[(usize, usize)]| -> Option<usize> {
            match dims {
                [(a, b)] if b - a == 1 && is_decimal(st.t(*a)) => st.t(*a).parse().ok(),
                _ => None,
            }
        };
        let val = |a: usize, b: usize| Val {
            text: template(&st.text, &st.toks[a..b]),
            line: st.line,
        };
        if j >= end {
            // Declared with no value: an empty text, or an empty array.
            match (decl, dims.len(), one_index(&dims)) {
                (Decl::None, _, _) => {}
                (_, 0, _) => out.push(Effect::Set(
                    name.clone(),
                    Held::Scalar(Val {
                        text: String::new(),
                        line: st.line,
                    }),
                )),
                (_, 1, Some(size)) if size <= 64 => {
                    out.push(Effect::Set(name.clone(), Held::Array(vec![None; size])))
                }
                _ => forget(&mut out),
            }
            continue;
        }
        let op = st.t(j).to_string();
        let (a, b) = (j + 1, end);
        if op == "=" && decl == Decl::None && !dims.is_empty() {
            // `$A[2] = ...`
            match one_index(&dims) {
                Some(i) if i < 64 => out.push(Effect::SetElem(name.clone(), i, val(a, b))),
                _ => forget(&mut out),
            }
        } else if op == "=" && dims.len() <= 1 {
            if a < b && st.is_op(a, "[") && st.is_op(b - 1, "]") {
                // `= [e0, e1, ...]`
                let mut items: Vec<Option<Val>> = Vec::new();
                let mut depth = 0i32;
                let mut from = a + 1;
                for i in a + 1..b - 1 {
                    if st.toks[i].k != K::Op {
                        continue;
                    }
                    match st.t(i) {
                        "(" | "[" => depth += 1,
                        ")" | "]" => depth -= 1,
                        "," if depth == 0 => {
                            items.push(Some(val(from, i)));
                            from = i + 1;
                        }
                        _ => {}
                    }
                }
                if from < b - 1 {
                    items.push(Some(val(from, b - 1)));
                }
                if let Some(size) = one_index(&dims)
                    && size <= 64
                    && items.len() < size
                {
                    items.resize(size, None);
                }
                out.push(Effect::Set(name.clone(), Held::Array(items)));
            } else if dims.is_empty() {
                out.push(Effect::Set(name.clone(), Held::Scalar(val(a, b))));
            } else {
                forget(&mut out);
            }
        } else {
            // `&=`, `+=` ...: no longer one text that was written somewhere.
            forget(&mut out);
        }
    }
    out
}

/// The variables that a statement of the function builds up (`$X &= ..`,
/// `$X += ..`): they hold no single text, and are shown as they are named.
fn built_up(stmts: &[Stmt]) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for st in stmts {
        for (p, _) in writes_of(st) {
            if st.toks.get(p + 1).is_some_and(|t| t.k == K::Op)
                && matches!(st.t(p + 1), "&=" | "+=" | "-=" | "*=" | "/=")
            {
                out.insert(st.t(p)[1..].to_ascii_uppercase());
            }
        }
    }
    out
}

fn apply(state: &mut State, effect: &Effect) {
    match effect {
        Effect::Set(name, held) => {
            state.insert(name.clone(), held.clone());
        }
        Effect::SetElem(name, i, val) => {
            let held = state
                .entry(name.clone())
                .or_insert_with(|| Held::Array(Vec::new()));
            match held {
                Held::Array(items) => {
                    if items.len() <= *i {
                        items.resize(*i + 1, None);
                    }
                    items[*i] = Some(val.clone());
                }
                _ => *held = Held::Unknown,
            }
        }
    }
}

/// `{$NAME}` gives `NAME`: a value that is one variable and nothing else.
fn sole_var(text: &str) -> Option<String> {
    let inner = text.strip_prefix("{$")?.strip_suffix('}')?;
    (!inner.is_empty()
        && inner
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_'))
    .then(|| inner.to_ascii_uppercase())
}

/// A value with the variable it is replaced by what that variable holds
/// on this way, when that is known. Returns the text, its line, and the
/// variable it came from.
fn resolve(val: &Val, state: &State) -> (String, u32, Option<String>) {
    let mut cur = val.clone();
    let mut from = None;
    for _ in 0..4 {
        let Some(name) = sole_var(&cur.text) else {
            break;
        };
        let Some(Held::Scalar(next)) = state.get(&name) else {
            break;
        };
        from.get_or_insert(name);
        cur = next.clone();
    }
    (cur.text, cur.line, from)
}

/// Where the `{...}` parts of a template stand.
fn groups(text: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut start = 0;
    for (i, c) in text.char_indices() {
        match c {
            '{' => {
                if depth == 0 {
                    start = i;
                }
                depth += 1;
            }
            '}' if depth > 0 => {
                depth -= 1;
                if depth == 0 {
                    out.push((start, i + 1));
                }
            }
            _ => {}
        }
    }
    out
}

/// The variables that alone are a `{...}` part of a template.
fn vars_in(text: &str) -> Vec<String> {
    groups(text)
        .into_iter()
        .filter_map(|(s, e)| sole_var(&text[s..e]))
        .collect()
}

/// A template where every `{$NAME}` part whose variable holds one literal
/// text on this way is replaced by that text. `used` gets the variables
/// and the lines that gave them the text.
fn fill(text: &str, state: &State, used: &mut Vec<(String, u32)>) -> String {
    let mut out = String::new();
    let mut last = 0;
    for (s, e) in groups(text) {
        out.push_str(&text[last..s]);
        let group = &text[s..e];
        let held = sole_var(group).and_then(|name| match state.get(&name) {
            Some(Held::Scalar(v)) if !v.text.contains('{') => Some((name, v)),
            _ => None,
        });
        match held {
            Some((name, v)) => {
                out.push_str(&v.text);
                used.push((name, v.line));
            }
            None => out.push_str(group),
        }
        last = e;
    }
    out.push_str(&text[last..]);
    out
}

/// The value of the attribute `what` on one way through the function. A
/// value that is one variable becomes what the variable holds; a GUID or
/// a Path keeps the name when that is no text with literal parts, because
/// `{$LIST}` says more than the call that filled `$LIST`. Then the
/// `{$NAME}` parts that hold a literal are filled in.
fn settle(what: &str, val: &Val, state: &State, notes: &mut Vec<String>) -> Val {
    let (mut text, mut line, from) = resolve(val, state);
    if what != "Type" && kind_of(Some(&text)) == "variable" {
        text = val.text.clone();
        line = val.line;
    } else if let Some(var) = from {
        notes.push(format!("{what} from ${var}"));
    }
    let mut used = Vec::new();
    let text = fill(&text, state, &mut used);
    for (name, at) in used {
        let note = format!("${name} from {at}");
        if !notes.contains(&note) {
            notes.push(note);
        }
    }
    Val { text, line }
}

/// The statements of a function as a tree of blocks. The line that opens
/// a block or a branch (`If .. Then`, `ElseIf ..`, `Case ..`, `While ..`)
/// is a statement of the tree too: it can hold a call.
enum Node {
    Stmt(usize),
    /// `If`/`ElseIf`/`Else`, `Select`, `Switch`: one of the arms runs, or
    /// none when there is no `Else` arm.
    Cond {
        arms: Vec<Vec<Node>>,
        has_else: bool,
    },
    /// `For`, `While`, `Do`: the body runs any number of times.
    Loop(Vec<Node>),
    /// `With`: the body runs once.
    Plain(Vec<Node>),
}

fn parse_nodes(stmts: &[Stmt], i: &mut usize, stop: &[&str]) -> Vec<Node> {
    let mut out = Vec::new();
    while *i < stmts.len() {
        let st = &stmts[*i];
        let head = st.head();
        if stop.contains(&head.as_str()) || head == "ENDFUNC" {
            break;
        }
        let block_if = head == "IF" && st.is(st.toks.len() - 1, K::Ident, "THEN");
        match head.as_str() {
            "IF" if block_if => {
                out.push(Node::Stmt(*i));
                *i += 1;
                let mut arms = Vec::new();
                let mut has_else = false;
                let mut arm = Vec::new();
                loop {
                    arm.extend(parse_nodes(stmts, i, &["ELSEIF", "ELSE", "ENDIF"]));
                    arms.push(std::mem::take(&mut arm));
                    let word = stmts.get(*i).map(Stmt::head).unwrap_or_default();
                    match word.as_str() {
                        "ELSE" => has_else = true,
                        // Its condition runs at the start of its branch.
                        "ELSEIF" => arm.push(Node::Stmt(*i)),
                        _ => {
                            *i += 1;
                            break;
                        }
                    }
                    *i += 1;
                }
                out.push(Node::Cond { arms, has_else });
            }
            "SELECT" | "SWITCH" => {
                let end = if head == "SELECT" {
                    "ENDSELECT"
                } else {
                    "ENDSWITCH"
                };
                out.push(Node::Stmt(*i));
                *i += 1;
                let mut arms = Vec::new();
                let mut has_else = false;
                // What stands before the first Case does not run.
                parse_nodes(stmts, i, &["CASE", end]);
                while let Some(next) = stmts.get(*i) {
                    if next.head() != "CASE" {
                        *i += 1;
                        break;
                    }
                    has_else |= next.is(1, K::Ident, "ELSE");
                    let mut arm = vec![Node::Stmt(*i)];
                    *i += 1;
                    arm.extend(parse_nodes(stmts, i, &["CASE", end]));
                    arms.push(arm);
                }
                out.push(Node::Cond { arms, has_else });
            }
            "FOR" | "WHILE" | "DO" => {
                // The opening line runs before every round, `Until` after it.
                let mut body = vec![Node::Stmt(*i)];
                *i += 1;
                body.extend(parse_nodes(stmts, i, &["NEXT", "WEND", "UNTIL"]));
                if stmts.get(*i).is_some_and(|st| st.head() == "UNTIL") {
                    body.push(Node::Stmt(*i));
                }
                *i += 1;
                out.push(Node::Loop(body));
            }
            "WITH" => {
                let mut body = vec![Node::Stmt(*i)];
                *i += 1;
                body.extend(parse_nodes(stmts, i, &["ENDWITH"]));
                *i += 1;
                out.push(Node::Plain(body));
            }
            _ => {
                out.push(Node::Stmt(*i));
                *i += 1;
            }
        }
    }
    out
}

/// What following the variables of a function ran into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Trouble {
    None,
    /// More ways than [`MAX_WAYS`]: the single variables were let go of,
    /// they are shown by their names from there on.
    Names,
    /// Still more ways, with the arrays alone: rows can be missing.
    Missing,
}

struct Walk<'a> {
    stmts: &'a [Stmt],
    followed: BTreeSet<String>,
    rows: Vec<ModOpRow>,
    trouble: Trouble,
}

impl Walk<'_> {
    fn merge(&mut self, mut ways: Vec<State>, more: Vec<State>) -> Vec<State> {
        for s in more {
            if !ways.contains(&s) {
                ways.push(s);
            }
        }
        if ways.len() > MAX_WAYS {
            // Too many to tell apart: keep the arrays, let go of the rest.
            self.trouble = self.trouble.max(Trouble::Names);
            let mut fewer: Vec<State> = Vec::new();
            for mut s in ways {
                for held in s.values_mut() {
                    if matches!(held, Held::Scalar(_)) {
                        *held = Held::Unknown;
                    }
                }
                if !fewer.contains(&s) {
                    fewer.push(s);
                }
            }
            ways = fewer;
            if ways.len() > MAX_WAYS {
                ways.truncate(MAX_WAYS);
                self.trouble = Trouble::Missing;
            }
        }
        ways
    }

    fn run(&mut self, nodes: &[Node], mut ways: Vec<State>, record: bool) -> Vec<State> {
        for node in nodes {
            match node {
                Node::Stmt(i) => ways = self.stmt(*i, ways, record),
                Node::Plain(body) => ways = self.run(body, ways, record),
                Node::Cond { arms, has_else } => {
                    let mut after = if *has_else { Vec::new() } else { ways.clone() };
                    for arm in arms {
                        let end = self.run(arm, ways.clone(), record);
                        after = self.merge(after, end);
                    }
                    ways = after;
                }
                Node::Loop(body) => {
                    // What the body leaves can be what it starts with the
                    // next time round: until nothing new comes.
                    for _ in 0..4 {
                        let end = self.run(body, ways.clone(), false);
                        let known = ways.len();
                        ways = self.merge(ways, end);
                        if ways.len() == known {
                            break;
                        }
                    }
                    let end = self.run(body, ways.clone(), record);
                    ways = self.merge(ways, end);
                }
            }
        }
        ways
    }

    fn stmt(&mut self, i: usize, ways: Vec<State>, record: bool) -> Vec<State> {
        let st = &self.stmts[i];
        if record {
            self.rows_of(st, &ways);
        }
        let head = st.head();
        if head == "RETURN" || head == "EXIT" {
            // Nothing after it runs on these ways.
            return Vec::new();
        }
        let effects = effects(st, &self.followed);
        if effects.is_empty() {
            return ways;
        }
        let mut changed = ways.clone();
        for s in &mut changed {
            for e in &effects {
                apply(s, e);
            }
        }
        if head == "IF" {
            // `If cond Then $X = ...`: both with and without the change.
            self.merge(ways, changed)
        } else {
            self.merge(Vec::new(), changed)
        }
    }

    /// The rows one statement gives, on each way it is reached.
    fn rows_of(&mut self, st: &Stmt, ways: &[State]) {
        let unknown = [State::new()];
        // A statement no way leads to (after a Return) is still listed.
        let ways = if ways.is_empty() { &unknown[..] } else { ways };
        // For every write of the statement the rows it gives on the ways.
        let mut slots: Vec<Vec<ModOpRow>> = Vec::new();
        for row in text_rows(st) {
            let mut found: Vec<ModOpRow> = Vec::new();
            for state in ways {
                let mut row = row.clone();
                let mut notes: Vec<String> = Vec::new();
                let at = row.line;
                let mut settled = |what: &str, text: &str| {
                    let val = Val {
                        text: text.to_string(),
                        line: at,
                    };
                    settle(what, &val, state, &mut notes)
                };
                let ty = settled("Type", &row.type_);
                row.type_ = ty.text;
                row.type_line = ty.line;
                row.guid = row.guid.map(|g| settled("GUID", &g).text);
                row.path = row.path.map(|p| settled("Path", &p).text);
                row.note = notes.join("; ");
                if !found.contains(&row) {
                    found.push(row);
                }
            }
            slots.push(found);
        }
        for at in 0..st.toks.len() {
            if st.toks[at].k != K::Ident || !st.is_op(at + 1, "(") {
                continue;
            }
            let Some(call) = node_call(st, at) else {
                continue;
            };
            let mut found: Vec<ModOpRow> = Vec::new();
            for state in ways {
                let row = node_row(st, at, &call, state);
                if !found.contains(&row) {
                    found.push(row);
                }
            }
            slots.push(found);
        }
        for (slot, found) in slots.into_iter().enumerate() {
            let n = found.len();
            for (k, mut row) in found.into_iter().enumerate() {
                row.slot = slot as u32;
                if n > 1 {
                    let sep = if row.note.is_empty() { "" } else { "; " };
                    row.note = format!("{}{sep}way {} of {n}", row.note, k + 1);
                }
                self.rows.push(row);
            }
        }
    }
}

/// The row of one XML-library call on one way through the function.
fn node_row(st: &Stmt, at: usize, call: &NodeCall, state: &State) -> ModOpRow {
    let mut row = ModOpRow {
        line: st.line,
        via: st.t(at).to_string(),
        type_: "-".into(),
        type_line: st.line,
        guid: None,
        path: None,
        note: String::new(),
        slot: 0,
        dropped: false,
    };
    let mut notes: Vec<String> = Vec::new();
    let put = |row: &mut ModOpRow, name: &str, val: &Val, notes: &mut Vec<String>| {
        if name.eq_ignore_ascii_case("Type") {
            let v = settle("Type", val, state, notes);
            row.type_ = v.text;
            row.type_line = v.line;
        } else if name.eq_ignore_ascii_case("GUID") {
            row.guid = Some(settle("GUID", val, state, notes).text);
        } else if name.eq_ignore_ascii_case("Path") {
            row.path = Some(settle("Path", val, state, notes).text);
        } else {
            let v = settle(name, val, state, notes);
            notes.push(format!("{name}={}", v.text));
        }
    };
    match call {
        NodeCall::Set { name, value } => {
            let val = Val {
                text: value.clone(),
                line: st.line,
            };
            put(&mut row, name, &val, &mut notes);
        }
        NodeCall::Delete { name } => notes.push(format!("deletes the attribute {name}")),
        NodeCall::Create { names, values } => {
            match (state.get(names), state.get(values)) {
                (Some(Held::Array(ns)), Some(Held::Array(vs))) => {
                    if ns.len() != vs.len() {
                        // The library compares the two UBounds first and
                        // returns with an error when they differ.
                        row.dropped = true;
                        notes.push(format!(
                            "NOT WRITTEN: ${names} has {} names, ${values} has {} values, and \
                             _XMLCREATECHILDWATTR makes no node when the counts differ",
                            ns.len(),
                            vs.len()
                        ));
                    }
                    // An element nothing was put into is an empty text.
                    let empty = Val {
                        text: String::new(),
                        line: st.line,
                    };
                    for (n, v) in ns.iter().zip(vs) {
                        let Some(n) = n else { continue };
                        put(&mut row, &n.text, v.as_ref().unwrap_or(&empty), &mut notes);
                    }
                }
                _ => {
                    row.type_ = "?".into();
                    notes.push(format!(
                        "what ${names} and ${values} hold here was not found"
                    ));
                }
            }
        }
    }
    row.note = notes.join("; ");
    row
}

/// The variables to follow in a function: the arrays handed to
/// `_XMLCREATECHILDWATTR`, and every variable that is a part of an
/// attribute value (`[$COMMAND, $GUID, $XPATH & "/Item"]`,
/// `Type='" & $MODE & "'`), or of the value of such a variable.
fn followed_vars(stmts: &[Stmt]) -> BTreeSet<String> {
    let built = built_up(stmts);
    let mut followed = BTreeSet::new();
    for st in stmts {
        for row in text_rows(st) {
            followed.extend(vars_in(&row.type_));
            followed.extend(row.guid.iter().flat_map(|g| vars_in(g)));
            followed.extend(row.path.iter().flat_map(|p| vars_in(p)));
        }
        for at in 0..st.toks.len() {
            if st.toks[at].k != K::Ident || !st.is_op(at + 1, "(") {
                continue;
            }
            match node_call(st, at) {
                Some(NodeCall::Create { names, values }) => {
                    followed.insert(names);
                    followed.insert(values);
                }
                Some(NodeCall::Set { value, .. }) => followed.extend(vars_in(&value)),
                _ => {}
            }
        }
    }
    // The variables in the elements of a followed array and in the value
    // of a followed variable.
    for _ in 0..3 {
        let mut more = BTreeSet::new();
        for st in stmts {
            for e in effects(st, &followed) {
                let vals: Vec<&Val> = match &e {
                    Effect::Set(_, Held::Array(items)) => items.iter().flatten().collect(),
                    Effect::Set(_, Held::Scalar(v)) | Effect::SetElem(_, _, v) => vec![v],
                    _ => Vec::new(),
                };
                more.extend(vals.iter().flat_map(|v| vars_in(&v.text)));
            }
        }
        let before = followed.len();
        followed.extend(more);
        if followed.len() == before {
            break;
        }
    }
    followed.retain(|v| !built.contains(v));
    followed
}

/// `$LINE = StringReplace($LINE, "***", $GUIDS)` in the lines after a text
/// was put into `$LINE`: the `***` of the row becomes `{$GUIDS}`.
fn placeholders(stmts: &[Stmt], rows: &mut [ModOpRow]) {
    for row in rows {
        let Some(var) = row.via.split(' ').next().filter(|v| v.starts_with('$')) else {
            continue;
        };
        let Some(at) = stmts.iter().position(|st| st.line == row.line) else {
            continue;
        };
        for st in stmts[at + 1..].iter().take(6) {
            if !(st.is(0, K::Var, var) && st.is_op(1, "=") && st.is(2, K::Ident, "STRINGREPLACE")) {
                continue;
            }
            let args = Index::call_args(st, 2);
            if args.len() < 3 || !args[0].eq_ignore_ascii_case(var) {
                continue;
            }
            let Some(old) = literal(&args[1]).filter(|o| !o.is_empty()) else {
                continue;
            };
            let new = template_of_text(&args[2]);
            let mut hit = false;
            let texts = [Some(&mut row.type_), row.guid.as_mut(), row.path.as_mut()];
            for text in texts.into_iter().flatten() {
                if text.contains(&old) {
                    *text = text.replace(&old, &new);
                    hit = true;
                }
            }
            if hit {
                let sep = if row.note.is_empty() { "" } else { "; " };
                row.note = format!("{}{sep}`{old}` replaced at {}", row.note, st.line);
            }
        }
    }
}

/// Every ModOp write of one function, in line order, and what following
/// its variables ran into.
pub fn rows_of_function(ix: &Index, f: &Func) -> (Vec<ModOpRow>, Trouble) {
    let stmts = &ix.stmts[f.stmts.0 as usize..f.stmts.1 as usize];
    if !stmts.iter().any(is_write) {
        return (Vec::new(), Trouble::None);
    }
    let body = &stmts[1.min(stmts.len())..];
    let mut i = 0;
    let tree = parse_nodes(body, &mut i, &[]);
    let mut walk = Walk {
        stmts: body,
        followed: followed_vars(body),
        rows: Vec::new(),
        trouble: Trouble::None,
    };
    walk.run(&tree, vec![State::new()], true);
    let mut rows = walk.rows;
    rows.sort_by_key(|r| r.line);
    placeholders(body, &mut rows);
    (rows, walk.trouble)
}

/// The ModOp writes of one statement outside the functions: nothing is
/// followed there.
pub fn rows_of_statement(st: &Stmt) -> Vec<ModOpRow> {
    if !is_write(st) {
        return Vec::new();
    }
    let mut walk = Walk {
        stmts: std::slice::from_ref(st),
        followed: BTreeSet::new(),
        rows: Vec::new(),
        trouble: Trouble::None,
    };
    walk.rows_of(st, &[]);
    walk.rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(src: &str) -> Vec<(u32, String, String, u32, String, String, String)> {
        let ix = Index::parse(src);
        let mut out = Vec::new();
        for f in &ix.funcs {
            let (rows, trouble) = rows_of_function(&ix, f);
            assert_eq!(trouble, Trouble::None);
            for r in rows {
                out.push((
                    r.line,
                    r.via,
                    r.type_,
                    r.type_line,
                    r.guid.unwrap_or_else(|| "-".into()),
                    r.path.unwrap_or_else(|| "-".into()),
                    r.note,
                ));
            }
        }
        out
    }

    fn row(
        line: u32,
        via: &str,
        ty: &str,
        type_line: u32,
        guid: &str,
        path: &str,
        note: &str,
    ) -> (u32, String, String, u32, String, String, String) {
        (
            line,
            via.into(),
            ty.into(),
            type_line,
            guid.into(),
            path.into(),
            note.into(),
        )
    }

    #[test]
    fn text_writes() {
        let got = rows(concat!(
            "Func SAVE($F, $GUID)\n",
            "FileWriteLine($F, \"<ModOp Type=\"\"add\"\" GUID='\" & $GUID & \"' Path=\"\"/Values/Building\"\">\")\n",
            "$OUT &= '<ModOp Type=\"addnextSibling\" GUID=\"100\" Path=\"/Values/Menu/Item[' & $I + 1 & ']\">' & @CRLF\n",
            "$OUT = \"<ModOp GUID='\" & $GUID & \"' Type='Remove' Path='\" & GETPATH($GUID, \"x\") & \"'/>\"\n",
            "FileWriteLine($F, \"</ModOp>\")\n",
            "FileWriteLine($F, \"<ModOps>\")\n",
            "If StringInStr($L, \"<ModOp \") Then Return\n",
            "EndFunc\n",
        ));
        assert_eq!(
            got,
            [
                row(
                    2,
                    "FileWriteLine",
                    "add",
                    2,
                    "{$GUID}",
                    "/Values/Building",
                    ""
                ),
                row(
                    3,
                    "$OUT &=",
                    "addnextSibling",
                    3,
                    "100",
                    "/Values/Menu/Item[{$I + 1}]",
                    ""
                ),
                // A string inside a call is no literal part of the text.
                row(
                    4,
                    "$OUT =",
                    "Remove",
                    4,
                    "{$GUID}",
                    "{GETPATH($GUID, \"x\")}",
                    ""
                ),
                row(7, "StringInStr", "-", 7, "-", "-", ""),
            ]
        );
    }

    #[test]
    fn attribute_values() {
        assert_eq!(
            attr("<ModOp Type=\"add\" Path='/a'>", "type").as_deref(),
            Some("add")
        );
        assert_eq!(
            attr("<ModOp Path='/a[{$X & \"'\"}]'>", "Path").as_deref(),
            Some("/a[{$X & \"'\"}]")
        );
        assert_eq!(attr("<ModOp ModType='x'>", "Type"), None);
        assert_eq!(kind_of(Some("{$A}")), "variable");
        assert_eq!(kind_of(Some("{$A}{$B}")), "mixed");
        assert_eq!(kind_of(Some("/Values")), "literal");
        assert_eq!(kind_of(None), "-");
    }

    #[test]
    fn arrays_in_the_lines_before_the_call() {
        let got = rows(concat!(
            "Func SAVE($GUID)\n",
            "Local $ARRATTR[3] =[\"Type\", \"GUID\", \"Path\"]\n",
            "Local $ARRVALS[3] =[\"Add\", \"25000087\", \"/Values/Menu\"]\n",
            "_XMLCREATECHILDWATTR(\"//ModOps\", \"ModOp\", $ARRATTR, $ARRVALS)\n",
            "$ARRVALS[0] = \"remove\"\n",
            "$ARRVALS[1] = $GUID\n",
            "_XMLCREATECHILDWATTR(\"//ModOps\", \"ModOp\", $ARRATTR, $ARRVALS)\n",
            "Local $ARRVALS[3] =[\"replace\", \"140011\", \"\"]\n",
            "$ARRVALS[2] = \"/Values/\" & $GUID\n",
            "_XMLCREATECHILDWATTR(\"//ModOps\", \"ModOp\", $ARRATTR, $ARRVALS)\n",
            "_XMLCREATECHILDWATTR(\"//Other\", \"Item\", $ARRATTR, $ARRVALS)\n",
            "EndFunc\n",
        ));
        let by = "_XMLCREATECHILDWATTR";
        assert_eq!(
            got,
            [
                row(4, by, "Add", 3, "25000087", "/Values/Menu", ""),
                row(7, by, "remove", 5, "{$GUID}", "/Values/Menu", ""),
                row(10, by, "replace", 8, "140011", "/Values/{$GUID}", ""),
            ]
        );
    }

    #[test]
    fn arrays_filled_in_the_branches_of_an_if() {
        let got = rows(concat!(
            "Func SAVE($ID)\n",
            "If $ID < 100 Then\n",
            "Local $ARRATTR[3] =[\"Type\", \"GUID\", \"Path\"]\n",
            "Local $ARRVALS[3] =[\"replace\", $ID, \"/\"]\n",
            "Else\n",
            "Local $ARRATTR[2] =[\"Type\", \"GUID\"]\n",
            "Local $ARRVALS[2] =[\"addnextsibling\", \"112790\"]\n",
            "EndIf\n",
            "_XMLCREATECHILDWATTR(\"//ModOps\", \"ModOp\", $ARRATTR, $ARRVALS)\n",
            "EndFunc\n",
        ));
        let by = "_XMLCREATECHILDWATTR";
        assert_eq!(
            got,
            [
                row(9, by, "replace", 4, "{$ID}", "/", "way 1 of 2"),
                row(9, by, "addnextsibling", 7, "112790", "-", "way 2 of 2"),
            ]
        );
    }

    #[test]
    fn type_from_a_variable_set_in_a_switch() {
        let got = rows(concat!(
            "Func SAVE($MODE, $MENU)\n",
            "Local $COMMAND = \"addPrevSibling\"\n",
            "Switch $MODE\n",
            "Case \"1\"\n",
            "$COMMAND = \"addNextSibling\"\n",
            "Case \"2\"\n",
            "$COMMAND = \"Replace\"\n",
            "EndSwitch\n",
            "Local $ARRATTR[2] =[\"Type\", \"GUID\"]\n",
            "Local $ARRVALS[2] =[$COMMAND, $MENU]\n",
            "_XMLCREATECHILDWATTR(\"//ModOps\", \"ModOp\", $ARRATTR, $ARRVALS)\n",
            "If $MODE Then Return\n",
            "_XMLSETATTRIB(\"//ModOp[1]\", \"Type\", \"addnextSibling\")\n",
            "_XMLSETATTRIB(\"//ModOp[1]\", \"GUID\", \"130248\")\n",
            "_XMLDELETEATTR(\"//ModOp[1]\", \"Path\")\n",
            "_XMLSETATTRIB(\"//Item[1]\", \"Type\", \"x\")\n",
            "EndFunc\n",
        ));
        let by = "_XMLCREATECHILDWATTR";
        assert_eq!(
            got,
            [
                // No `Case Else`: the value from before the Switch stays one way.
                row(
                    11,
                    by,
                    "addPrevSibling",
                    2,
                    "{$MENU}",
                    "-",
                    "Type from $COMMAND; way 1 of 3"
                ),
                row(
                    11,
                    by,
                    "addNextSibling",
                    5,
                    "{$MENU}",
                    "-",
                    "Type from $COMMAND; way 2 of 3"
                ),
                row(
                    11,
                    by,
                    "Replace",
                    7,
                    "{$MENU}",
                    "-",
                    "Type from $COMMAND; way 3 of 3"
                ),
                row(13, "_XMLSETATTRIB", "addnextSibling", 13, "-", "-", ""),
                row(14, "_XMLSETATTRIB", "-", 14, "130248", "-", ""),
                row(
                    15,
                    "_XMLDELETEATTR",
                    "-",
                    15,
                    "-",
                    "-",
                    "deletes the attribute Path"
                ),
            ]
        );
    }

    #[test]
    fn loops_and_returns() {
        let got = rows(concat!(
            "Func SAVE($N)\n",
            "Local $A[1] =[\"Type\"]\n",
            "Local $V[1] =[\"add\"]\n",
            "For $I = 1 To $N\n",
            "_XMLCREATECHILDWATTR(\"//ModOps\", \"ModOp\", $A, $V)\n",
            "$V[0] = \"remove\"\n",
            "Next\n",
            "If $N Then\n",
            "$V[0] = \"merge\"\n",
            "Return\n",
            "EndIf\n",
            "_XMLCREATECHILDWATTR(\"//ModOps\", \"ModOp\", $A, $V)\n",
            "EndFunc\n",
        ));
        let by = "_XMLCREATECHILDWATTR";
        assert_eq!(
            got,
            [
                // The second time round the loop the value of its end is there.
                row(5, by, "add", 3, "-", "-", "way 1 of 2"),
                row(5, by, "remove", 6, "-", "-", "way 2 of 2"),
                // `merge` does not come here: its branch returns.
                row(12, by, "add", 3, "-", "-", "way 1 of 2"),
                row(12, by, "remove", 6, "-", "-", "way 2 of 2"),
            ]
        );
    }

    #[test]
    fn counts_that_differ_and_values_built_up() {
        let got = rows(concat!(
            "Func SAVE($LIST)\n",
            "Local $A[3] =[\"Type\", \"GUID\", \"Path\"]\n",
            "Local $V[2] =[\"addNextSibling\", \"501683\"]\n",
            "_XMLCREATECHILDWATTR(\"//ModOps\", \"ModOp\", $A, $V)\n",
            "Local $READ = \"\"\n",
            "For $I = 1 To $LIST[0]\n",
            "If $I > 1 Then $READ &= \",\"\n",
            "$READ &= $LIST[$I]\n",
            "Next\n",
            "Local $V[3] =[\"add\", $READ]\n",
            "_XMLCREATECHILDWATTR(\"//ModOps\", \"ModOp\", $A, $V)\n",
            "Local $LINE = \"<ModOp Type='add' GUID=\" & \"'***'\" & \" Path='/Values'>\"\n",
            "$LINE = StringReplace($LINE, \"***\", $READ)\n",
            "EndFunc\n",
        ));
        let by = "_XMLCREATECHILDWATTR";
        assert_eq!(
            got,
            [
                row(
                    4,
                    by,
                    "addNextSibling",
                    3,
                    "501683",
                    "-",
                    "NOT WRITTEN: $A has 3 names, $V has 2 values, and _XMLCREATECHILDWATTR \
                     makes no node when the counts differ"
                ),
                // `$READ` is built up in a loop: it stays a name. The third
                // element was never set: an empty text.
                row(11, by, "add", 10, "{$READ}", "", ""),
                row(
                    12,
                    "$LINE =",
                    "add",
                    12,
                    "{$READ}",
                    "/Values",
                    "`***` replaced at 13"
                ),
            ]
        );
    }

    #[test]
    fn lines_that_open_a_block_are_read_too() {
        let got = rows(concat!(
            "Func SAVE($L)\n",
            "Local $A[1] =[\"Type\"]\n",
            "Local $V[1] =[\"add\"]\n",
            "If _XMLCREATECHILDWATTR(\"//ModOps\", \"ModOp\", $A, $V) = -1 Then\n",
            "$V[0] = \"remove\"\n",
            "ElseIf StringLeft($L, 6) = \"<ModOp\" Then\n",
            "$V[0] = \"merge\"\n",
            "EndIf\n",
            "While _XMLCREATECHILDWATTR(\"//ModOps\", \"ModOp\", $A, $V)\n",
            "WEnd\n",
            "Switch $L\n",
            "Case FileWriteLine($L, \"<ModOp Type='replace'>\")\n",
            "EndSwitch\n",
            "EndFunc\n",
        ));
        let by = "_XMLCREATECHILDWATTR";
        assert_eq!(
            got,
            [
                row(4, by, "add", 3, "-", "-", ""),
                row(6, "-", "-", 6, "-", "-", ""),
                row(9, by, "add", 3, "-", "-", "way 1 of 3"),
                row(9, by, "remove", 5, "-", "-", "way 2 of 3"),
                row(9, by, "merge", 7, "-", "-", "way 3 of 3"),
                row(12, "FileWriteLine", "replace", 12, "-", "-", ""),
            ]
        );
    }

    #[test]
    fn variables_that_hold_a_literal_are_filled_in() {
        let got = rows(concat!(
            "Func MENU($F, $MENUID, $POS, $FLAG)\n",
            "Local $XPATH = \"/Values/BuildingList\"\n",
            "Local $LINE = \"<ModOp Type='add' GUID='\" & $MENUID & \"' Path='\" & $XPATH & \"/Item[\" & $POS & \"]'>\"\n",
            "If $FLAG Then $XPATH = \"/Values/Other\"\n",
            "$POS = GUICtrlRead($FLAG)\n",
            "Local $A[3] =[\"Type\", \"GUID\", \"Path\"]\n",
            "Local $V[3] =[\"remove\", $MENUID, $XPATH & \"/Item[\" & $POS & \"]\"]\n",
            "_XMLCREATECHILDWATTR(\"//ModOps\", \"ModOp\", $A, $V)\n",
            "EndFunc\n",
        ));
        let by = "_XMLCREATECHILDWATTR";
        assert_eq!(
            got,
            [
                row(
                    3,
                    "$LINE =",
                    "add",
                    3,
                    "{$MENUID}",
                    "/Values/BuildingList/Item[{$POS}]",
                    "$XPATH from 2"
                ),
                row(
                    8,
                    by,
                    "remove",
                    7,
                    "{$MENUID}",
                    "/Values/BuildingList/Item[{$POS}]",
                    "$XPATH from 2; way 1 of 2"
                ),
                row(
                    8,
                    by,
                    "remove",
                    7,
                    "{$MENUID}",
                    "/Values/Other/Item[{$POS}]",
                    "$XPATH from 4; way 2 of 2"
                ),
            ]
        );
    }

    #[test]
    fn template_keeps_the_source_of_what_is_not_literal() {
        assert_eq!(template_of_text("\"a\" & $B & \"c\""), "a{$B}c");
        assert_eq!(template_of_text("$B"), "{$B}");
        assert_eq!(
            template_of_text("\"x='\" & FOO($A, \"lit\") & \"'\""),
            "x='{FOO($A, \"lit\")}'"
        );
        assert_eq!(template_of_text("\"\""), "");
    }
}
