//! Reads an AutoIt source file into an index: functions, calls, variables,
//! string literals. Names are matched without regard to case.

use std::collections::{HashMap, HashSet};

use crate::takes::is_registrar;

/// Kind of a token.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum K {
    Ident,
    Var,
    Str,
    Num,
    Macro,
    Op,
}

/// A token: its kind and where it stands in the statement text.
#[derive(Clone, Copy, Debug)]
pub struct Tok {
    pub k: K,
    pub s: u32,
    pub e: u32,
}

/// One statement: a line, with its continuation lines joined to it.
pub struct Stmt {
    pub line: u32,
    pub text: String,
    pub toks: Vec<Tok>,
    pub func: Option<u32>,
}

impl Stmt {
    pub fn t(&self, i: usize) -> &str {
        &self.text[self.toks[i].s as usize..self.toks[i].e as usize]
    }
    pub fn is(&self, i: usize, k: K, word: &str) -> bool {
        i < self.toks.len() && self.toks[i].k == k && self.t(i).eq_ignore_ascii_case(word)
    }
    pub fn is_op(&self, i: usize, op: &str) -> bool {
        i < self.toks.len() && self.toks[i].k == K::Op && self.t(i) == op
    }
    /// The first word of the statement in capitals, if it starts with a word.
    pub fn head(&self) -> String {
        match self.toks.first() {
            Some(t) if t.k == K::Ident => self.t(0).to_ascii_uppercase(),
            _ => String::new(),
        }
    }
    /// The text inside a string token, doubled quotes made single.
    pub fn str_val(&self, i: usize) -> String {
        unquote(self.t(i))
    }
}

pub fn unquote(raw: &str) -> String {
    let Some(q) = raw.chars().next() else {
        return String::new();
    };
    let inner = &raw[1..];
    let inner = inner.strip_suffix(q).unwrap_or(inner);
    let two: String = [q, q].iter().collect();
    inner.replace(&two, &q.to_string())
}

pub fn is_id(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

/// Splits one statement into tokens. Returns the tokens and where a `;`
/// comment starts (the text length when there is none).
pub fn tokenize(text: &str) -> (Vec<Tok>, usize) {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        let s = i;
        let k = match c {
            b' ' | b'\t' | b'\r' | b'\n' => {
                i += 1;
                continue;
            }
            b';' => return (out, i),
            b'"' | b'\'' => {
                i += 1;
                while i < b.len() {
                    if b[i] == c {
                        if i + 1 < b.len() && b[i + 1] == c {
                            i += 2;
                            continue;
                        }
                        i += 1;
                        break;
                    }
                    i += 1;
                }
                K::Str
            }
            b'$' | b'@' => {
                i += 1;
                while i < b.len() && is_id(b[i]) {
                    i += 1;
                }
                if c == b'$' { K::Var } else { K::Macro }
            }
            _ if c.is_ascii_alphabetic() || c == b'_' => {
                while i < b.len() && is_id(b[i]) {
                    i += 1;
                }
                K::Ident
            }
            _ if c.is_ascii_digit() => {
                while i < b.len() && (is_id(b[i]) || b[i] == b'.') {
                    i += 1;
                }
                K::Num
            }
            _ if c >= 0x80 => {
                while i < b.len() && b[i] >= 0x80 {
                    i += 1;
                }
                K::Op
            }
            _ => {
                let two = b.get(i + 1).copied();
                let pair = matches!(
                    (c, two),
                    (
                        b'&' | b'+' | b'-' | b'*' | b'/' | b'=' | b'<' | b'>',
                        Some(b'=')
                    ) | (b'<', Some(b'>'))
                );
                i += if pair { 2 } else { 1 };
                K::Op
            }
        };
        out.push(Tok {
            k,
            s: s as u32,
            e: i as u32,
        });
    }
    (out, b.len())
}

pub struct Func {
    pub name: String,
    pub start: u32,
    pub end: u32,
    pub params: String,
    /// First and one-past-last statement of the body, `Func` line included.
    pub stmts: (u32, u32),
}

impl Func {
    pub fn len(&self) -> u32 {
        self.end - self.start + 1
    }
}

/// One parameter of a function.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Param {
    /// The name in capitals, without `$`.
    pub name: String,
    pub byref: bool,
    /// `Const`: the function cannot write it.
    pub constant: bool,
    /// It has a default value: a caller may leave it out.
    pub optional: bool,
}

/// The parameters between the brackets of a `Func` line.
pub fn params_of(text: &str) -> Vec<Param> {
    let (toks, _) = tokenize(text);
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut cur: Option<Param> = None;
    let mut byref = false;
    let mut constant = false;
    for t in &toks {
        let s = &text[t.s as usize..t.e as usize];
        match t.k {
            K::Op if s == "(" || s == "[" => depth += 1,
            K::Op if s == ")" || s == "]" => depth -= 1,
            K::Op if s == "," && depth == 0 => {
                out.extend(cur.take());
                byref = false;
                constant = false;
            }
            K::Op if s == "=" && depth == 0 => {
                if let Some(p) = cur.as_mut() {
                    p.optional = true;
                }
            }
            K::Ident if depth == 0 && cur.is_none() && s.eq_ignore_ascii_case("ByRef") => {
                byref = true;
            }
            K::Ident if depth == 0 && cur.is_none() && s.eq_ignore_ascii_case("Const") => {
                constant = true;
            }
            K::Var if depth == 0 && cur.is_none() => {
                cur = Some(Param {
                    name: s[1..].to_ascii_uppercase(),
                    byref,
                    constant,
                    optional: false,
                });
            }
            _ => {}
        }
    }
    out.extend(cur);
    out
}

/// The arguments of the call whose name token is `name_at`, as token ranges
/// `[from, to)`. Empty when no `(` follows the name.
pub fn arg_ranges(st: &Stmt, name_at: usize) -> Vec<(usize, usize)> {
    let mut args = Vec::new();
    if !st.is_op(name_at + 1, "(") {
        return args;
    }
    let mut depth = 0i32;
    let mut from = name_at + 2;
    for i in name_at + 1..st.toks.len() {
        if st.toks[i].k != K::Op {
            continue;
        }
        match st.t(i) {
            "(" | "[" => depth += 1,
            ")" | "]" => {
                depth -= 1;
                if depth == 0 {
                    if i > from || !args.is_empty() {
                        args.push((from, i));
                    }
                    return args;
                }
            }
            "," if depth == 1 => {
                args.push((from, i));
                from = i + 1;
            }
            _ => {}
        }
    }
    args
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CallKind {
    /// `NAME(`
    Call,
    /// The name handed to AdlibRegister, HotKeySet, GUIRegisterMsg, Call ...:
    /// as a string, or as the bare name.
    ByName,
    /// The name as a string somewhere else; may be a chance match.
    ByNameMaybe,
    /// The bare name without `(` somewhere else: the function as a value.
    ByRef,
}

pub struct CallSite {
    pub line: u32,
    pub caller: Option<u32>,
    pub callee: u32,
    pub kind: CallKind,
    /// For by-name uses: the call the string stands in, or the variable
    /// it is given to.
    pub via: String,
    /// The statement and the token of the name; `u32::MAX` for a name
    /// that stands in a directive.
    pub at: (u32, u32),
}

impl CallSite {
    /// Can the function run through this place? A call, the bare name as
    /// a value, a name handed to something that runs it. Not: a text that
    /// only equals the name, and a name handed to a built-in that does
    /// not run it (`AdlibUnRegister`, `IsFunc` ...).
    pub fn runs(&self) -> bool {
        match self.kind {
            CallKind::Call | CallKind::ByRef => true,
            CallKind::ByName => !crate::takes::only_names(&self.via),
            CallKind::ByNameMaybe => false,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Decl {
    None,
    Global,
    Local,
    Dim,
}

pub struct VarRef {
    pub var: u32,
    pub line: u32,
    pub func: Option<u32>,
    pub write: bool,
    pub decl: Decl,
    /// The write changes what the variable holds. False only for a
    /// declaring word without a value and without dimensions (`Global $A`,
    /// `Dim $A`): "Declaring a variable with a simple value in the same
    /// scope will not change the value in the variable" (AutoIt help,
    /// keyword Dim). With dimensions the array is made anew, and the
    /// members of an `Enum` get the values it counts out.
    pub sets: bool,
}

pub struct StrLit {
    pub line: u32,
    pub text: String,
}

pub struct Index {
    /// `lines[n]` is line n of the file; `lines[0]` is empty.
    pub lines: Vec<String>,
    pub stmts: Vec<Stmt>,
    pub funcs: Vec<Func>,
    pub func_by_name: HashMap<String, u32>,
    func_of_line: Vec<u32>,
    pub calls: Vec<CallSite>,
    pub var_names: Vec<String>,
    pub var_ids: HashMap<String, u32>,
    pub refs: Vec<VarRef>,
    /// (function, variable) pairs that are parameters or `Local`/`Static`,
    /// with the line of the first such declaration. From that line on the
    /// name means the local one.
    pub locals: HashMap<(u32, u32), u32>,
    pub globals: HashSet<u32>,
    pub strings: Vec<StrLit>,
    /// (variable, statement) where a GUI creation is assigned to a variable,
    /// in statement order.
    pub gui: Vec<(u32, u32)>,
    /// The functions of the file that give back a window or a control they
    /// make, with what they make.
    pub makers: HashMap<u32, Maker>,
    /// First line of the program's own code; before it stand the libraries.
    pub own_from: u32,
    /// `#OnAutoItStartRegister "NAME"` lines: (line, name).
    start_registers: Vec<(u32, String)>,
    /// For a text that is a call by name because a function of the file or
    /// a variable takes it there: how that is known, by (statement, token).
    pub taking: HashMap<(u32, u32), String>,
    /// The variables of the file that take a function.
    pub takers: Vec<crate::takes::Taker>,
    /// The places where a function is taken and its name is not in the
    /// text.
    pub unread: Vec<crate::takes::Unread>,
}

/// The directive that names a function to run at the start.
const START_REGISTER: &str = "#ONAUTOITSTARTREGISTER";

/// The name of the innermost call a token stands in; `stack` holds, for
/// each open bracket, the name token before it.
fn enclosing_call(st: &Stmt, stack: &[Option<usize>]) -> String {
    stack
        .iter()
        .rev()
        .find_map(|p| *p)
        .map(|p| st.t(p).to_string())
        .unwrap_or_default()
}

/// The assignment operators of AutoIt (help: Language Reference, Operators).
pub const ASSIGN_OPS: &[&str] = &["=", "&=", "+=", "-=", "*=", "/="];

/// Token positions of the variables a statement writes, with how each is
/// declared. `$X = ..`, `$X[1] &= ..`, `Global $A = 1, $B`, `For $I = ..`.
pub fn writes_of(st: &Stmt) -> Vec<(usize, Decl)> {
    let mut out = Vec::new();
    let n = st.toks.len();
    let mut start = 0;
    // `If cond Then statement` on one line: the statement starts after Then.
    if st.is(0, K::Ident, "IF") {
        match (1..n).find(|&i| st.is(i, K::Ident, "THEN")) {
            Some(i) if i + 1 < n => start = i + 1,
            _ => return out,
        }
    }
    let mut i = start;
    let mut decl = Decl::None;
    while i < n && st.toks[i].k == K::Ident {
        let w = st.t(i).to_ascii_uppercase();
        match w.as_str() {
            "GLOBAL" => decl = Decl::Global,
            // `Enum` without a scope word behaves like `Dim` (AutoIt help,
            // keyword Enum); a bare `Const` is taken the same way. `Dim` in a
            // function uses the global of that name when there is one.
            "DIM" | "REDIM" | "CONST" | "ENUM" if decl == Decl::None => decl = Decl::Dim,
            "LOCAL" | "STATIC" if decl != Decl::Global => decl = Decl::Local,
            "LOCAL" | "STATIC" | "DIM" | "REDIM" | "CONST" | "ENUM" => {}
            // `Enum Step *2 $A, $B`: the step is no name.
            "STEP" if decl != Decl::None => {
                while i + 1 < n && st.toks[i + 1].k != K::Var {
                    i += 1;
                }
            }
            "FOR" if i == start => {
                if i + 1 < n && st.toks[i + 1].k == K::Var {
                    out.push((i + 1, Decl::None));
                }
                return out;
            }
            _ => break,
        }
        i += 1;
    }
    if decl != Decl::None {
        let mut depth = 0i32;
        let mut at_item = true;
        for j in i..n {
            match st.toks[j].k {
                K::Op => match st.t(j) {
                    "(" | "[" => depth += 1,
                    ")" | "]" => depth -= 1,
                    "," if depth == 0 => {
                        at_item = true;
                        continue;
                    }
                    _ => {}
                },
                K::Var if at_item && depth == 0 => out.push((j, decl)),
                _ => {}
            }
            at_item = false;
        }
        return out;
    }
    if i < n && i == start && st.toks[i].k == K::Var {
        let mut j = i + 1;
        while st.is_op(j, "[") {
            let mut depth = 0i32;
            while j < n {
                if st.is_op(j, "[") {
                    depth += 1;
                } else if st.is_op(j, "]") {
                    depth -= 1;
                    if depth == 0 {
                        j += 1;
                        break;
                    }
                }
                j += 1;
            }
        }
        if j < n && st.toks[j].k == K::Op && ASSIGN_OPS.contains(&st.t(j)) {
            out.push((i, Decl::None));
        }
    }
    out
}

/// The value of a number token: `12`, `0.5`, `0x1F`.
pub fn number(text: &str) -> Option<f64> {
    if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        return u64::from_str_radix(hex, 16).ok().map(|v| v as f64);
    }
    text.parse::<f64>().ok()
}

/// A number with its signs, as the decompiler writes it: `5`, `+ -1`.
pub fn signed_number(st: &Stmt, a: usize, b: usize) -> Option<f64> {
    let mut i = a;
    let mut neg = false;
    while i < b && st.toks[i].k == K::Op && matches!(st.t(i), "+" | "-") {
        neg ^= st.t(i) == "-";
        i += 1;
    }
    if i + 1 != b || st.toks[i].k != K::Num {
        return None;
    }
    number(st.t(i)).map(|v| if neg { -v } else { v })
}

/// A number as text: whole numbers without a fraction.
pub fn show_number(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

/// The token after the index groups `[..][..]` that start at `j`.
pub fn skip_index(st: &Stmt, mut j: usize) -> usize {
    let n = st.toks.len();
    while st.is_op(j, "[") {
        let mut depth = 0i32;
        while j < n {
            if st.toks[j].k == K::Op {
                match st.t(j) {
                    "[" | "(" => depth += 1,
                    "]" | ")" => depth -= 1,
                    _ => {}
                }
            }
            j += 1;
            if depth == 0 {
                break;
            }
        }
    }
    j
}

/// Where the list item that starts at `from` ends: the next comma outside
/// brackets, or the end of the statement.
pub fn item_end(st: &Stmt, from: usize) -> usize {
    let mut depth = 0i32;
    for j in from..st.toks.len() {
        if st.toks[j].k != K::Op {
            continue;
        }
        match st.t(j) {
            "(" | "[" => depth += 1,
            ")" | "]" => depth -= 1,
            "," if depth == 0 => return j,
            _ => {}
        }
    }
    st.toks.len()
}

/// The token of the bracket that closes the one at `open`.
pub fn closing(st: &Stmt, open: usize) -> Option<usize> {
    let mut depth = 0i32;
    for j in open..st.toks.len() {
        if st.toks[j].k != K::Op {
            continue;
        }
        match st.t(j) {
            "(" | "[" => depth += 1,
            ")" | "]" => {
                depth -= 1;
                if depth == 0 {
                    return Some(j);
                }
            }
            _ => {}
        }
    }
    None
}

/// The text of the tokens `[a, b)` as written.
pub fn text_of(st: &Stmt, a: usize, b: usize) -> &str {
    if a >= b || b > st.toks.len() {
        return "";
    }
    &st.text[st.toks[a].s as usize..st.toks[b - 1].e as usize]
}

/// The value of a member of an `Enum` line.
#[derive(Clone, Debug, PartialEq)]
pub enum EnumVal {
    Number(f64),
    /// What the line gives as the start, and how many steps after it.
    Expr {
        base: String,
        steps: u32,
    },
}

/// One `Enum` line: its step, and each member with its value.
pub struct EnumLine {
    /// `+`, `-` or `*`, and by how much.
    pub step: (u8, f64),
    /// (token of the member, its value), in the order of the line.
    pub members: Vec<(usize, EnumVal)>,
}

impl EnumLine {
    pub fn show(&self, v: &EnumVal) -> String {
        match v {
            EnumVal::Number(n) => show_number(*n),
            EnumVal::Expr { base, steps: 0 } => base.clone(),
            EnumVal::Expr { base, steps } => {
                let by = show_number(self.step.1 * f64::from(*steps));
                match self.step.0 {
                    b'*' => format!("{base}, {steps} steps of *{}", show_number(self.step.1)),
                    b'-' => format!("{base} - {by}"),
                    _ => format!("{base} + {by}"),
                }
            }
        }
    }
}

/// The members of an `Enum` line with their values; None for another line.
/// The first member is 0 and each next one is one more; with `Step *n` the
/// first is 1 and each next one is n times the last; a member with `= value`
/// starts from there (AutoIt help, keyword Enum).
pub fn enum_line(st: &Stmt) -> Option<EnumLine> {
    let ws = writes_of(st);
    let &(first, _) = ws.first()?;
    if !(0..first).any(|i| st.is(i, K::Ident, "ENUM")) {
        return None;
    }
    let mut step = (b'+', 1.0f64);
    if let Some(s) = (0..first).find(|&i| st.is(i, K::Ident, "STEP")) {
        let mut j = s + 1;
        if j < first && st.toks[j].k == K::Op {
            step.0 = st.t(j).as_bytes()[0];
            j += 1;
        }
        if j < first && st.toks[j].k == K::Num {
            step.1 = number(st.t(j)).unwrap_or(1.0);
        }
    }
    let mut members = Vec::new();
    let mut last: Option<EnumVal> = None;
    for &(p, _) in &ws {
        let val = if st.is_op(p + 1, "=") {
            let end = item_end(st, p + 1);
            match signed_number(st, p + 2, end) {
                Some(v) => EnumVal::Number(v),
                None => EnumVal::Expr {
                    base: text_of(st, p + 2, end).to_string(),
                    steps: 0,
                },
            }
        } else {
            match &last {
                None => EnumVal::Number(if step.0 == b'*' { 1.0 } else { 0.0 }),
                Some(EnumVal::Number(v)) => EnumVal::Number(match step.0 {
                    b'*' => v * step.1,
                    b'-' => v - step.1,
                    _ => v + step.1,
                }),
                Some(EnumVal::Expr { base, steps }) => EnumVal::Expr {
                    base: base.clone(),
                    steps: steps + 1,
                },
            }
        };
        last = Some(val.clone());
        members.push((p, val));
    }
    Some(EnumLine { step, members })
}

/// What a creating call makes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Maker {
    /// `Button`, `Input` ...; `GUI` for a window.
    pub kind: String,
    /// Which argument of the call is the text of the control, counted from
    /// 0; None when the kind has no text or it cannot be told.
    pub text: Option<usize>,
}

/// The controls whose first argument is no text (AutoIt help, the
/// GUICtrlCreate... pages).
const NO_TEXT: &[&str] = &[
    "TAB",
    "PROGRESS",
    "SLIDER",
    "GRAPHIC",
    "DUMMY",
    "OBJ",
    "UPDOWN",
    "CONTEXTMENU",
    "TREEVIEW",
];

/// What a built-in creating call makes: `GUICreate` a window,
/// `GUICtrlCreate<Kind>` a control of that kind.
pub fn builtin_maker(name: &str) -> Option<Maker> {
    if name.eq_ignore_ascii_case("GUICreate") {
        return Some(Maker {
            kind: "GUI".to_string(),
            text: Some(0),
        });
    }
    let kind = name
        .get(13..)
        .filter(|k| !k.is_empty() && name[..13].eq_ignore_ascii_case("GUICtrlCreate"))?;
    Some(Maker {
        kind: kind.to_string(),
        text: (!NO_TEXT.iter().any(|n| kind.eq_ignore_ascii_case(n))).then_some(0),
    })
}

/// The token of `Return` in a statement that returns: at its start, or
/// after the `Then` of a one-line `If`.
pub fn return_at(st: &Stmt) -> Option<usize> {
    if st.is(0, K::Ident, "RETURN") {
        return Some(0);
    }
    if !st.is(0, K::Ident, "IF") {
        return None;
    }
    let mut depth = 0i32;
    for i in 1..st.toks.len() {
        match st.toks[i].k {
            K::Op => match st.t(i) {
                "(" | "[" => depth += 1,
                ")" | "]" => depth -= 1,
                _ => {}
            },
            K::Ident if depth == 0 && st.t(i).eq_ignore_ascii_case("Then") => {
                return st.is(i + 1, K::Ident, "RETURN").then_some(i + 1);
            }
            _ => {}
        }
    }
    None
}

/// Is the value in the tokens `[a, b)` nothing, a number, a text or a
/// keyword such as `False`: a value that is no window and no control?
fn plain_value(st: &Stmt, a: usize, b: usize) -> bool {
    a >= b
        || signed_number(st, a, b).is_some()
        || (a + 1 == b
            && (st.toks[a].k == K::Str
                || ["FALSE", "TRUE", "NULL", "DEFAULT"]
                    .iter()
                    .any(|w| st.is(a, K::Ident, w))))
}

/// The token of the name when the tokens `[a, b)` are one call `NAME(..)`.
fn whole_call(st: &Stmt, a: usize, b: usize) -> Option<usize> {
    (b >= a + 3
        && st.toks[a].k == K::Ident
        && st.is_op(a + 1, "(")
        && closing(st, a + 1) == Some(b - 1))
    .then_some(a)
}

/// Is this name a GUI creation call (`GUICreate`, `GUICtrlCreate*`,
/// `_GUICtrl*_Create`)?
pub fn is_gui_create(upper: &str) -> bool {
    upper == "GUICREATE"
        || upper.starts_with("GUICTRLCREATE")
        || (upper.starts_with("_GUI") && upper.contains("CREATE"))
}

impl Index {
    /// Reads the text of an AutoIt file. A numbered copy, every line
    /// `NNNNN: text`, keeps its numbers.
    pub fn parse(text: &str) -> Index {
        let mut lines: Vec<String> = vec![String::new()];
        let numbered = text
            .lines()
            .find(|l| !l.trim().is_empty())
            .is_some_and(|l| split_number(l).is_some());
        // The first line a numbered copy holds: a part of the file has no
        // lines before it.
        let mut first = usize::MAX;
        for l in text.lines() {
            if numbered {
                if let Some((n, rest)) = split_number(l) {
                    if lines.len() <= n {
                        lines.resize(n + 1, String::new());
                    }
                    lines[n] = rest.to_string();
                    first = first.min(n);
                }
            } else {
                lines.push(l.to_string());
            }
        }
        let mut ix = Index {
            lines,
            stmts: Vec::new(),
            funcs: Vec::new(),
            func_by_name: HashMap::new(),
            func_of_line: Vec::new(),
            calls: Vec::new(),
            var_names: Vec::new(),
            var_ids: HashMap::new(),
            refs: Vec::new(),
            locals: HashMap::new(),
            globals: HashSet::new(),
            strings: Vec::new(),
            gui: Vec::new(),
            makers: HashMap::new(),
            own_from: 1,
            start_registers: Vec::new(),
            taking: HashMap::new(),
            takers: Vec::new(),
            unread: Vec::new(),
        };
        ix.read_stmts();
        ix.read_uses();
        crate::takes::classify(&mut ix);
        ix.read_makers();
        ix.own_from = ix.guess_own_from();
        if numbered && first != usize::MAX {
            ix.own_from = ix.own_from.max(first as u32);
        }
        ix
    }

    pub fn last_line(&self) -> u32 {
        (self.lines.len() - 1) as u32
    }

    pub fn func_at(&self, line: u32) -> Option<u32> {
        match self.func_of_line.get(line as usize) {
            Some(&f) if f != u32::MAX => Some(f),
            _ => None,
        }
    }

    pub fn func_name_at(&self, line: u32) -> &str {
        match self.func_at(line) {
            Some(f) => &self.funcs[f as usize].name,
            None => "<top level>",
        }
    }

    /// What a call of this name makes: a built-in creating call, or a
    /// function of the file that gives back what it makes.
    pub fn maker(&self, name: &str) -> Option<Maker> {
        builtin_maker(name).or_else(|| {
            let f = self.func_by_name.get(&name.to_ascii_uppercase())?;
            self.makers.get(f).cloned()
        })
    }

    /// Which functions give back a window or a control they make: every
    /// `Return` that gives more than a plain value gives a creation of the
    /// same kind. Then the variables that take what such a function gives.
    fn read_makers(&mut self) {
        // The Return statements of each function: (statement, first token
        // of the value).
        let mut returns: Vec<Vec<(usize, usize)>> = vec![Vec::new(); self.funcs.len()];
        for (si, st) in self.stmts.iter().enumerate() {
            if let Some(f) = st.func
                && let Some(r) = return_at(st)
            {
                returns[f as usize].push((si, r + 1));
            }
        }
        // A function that returns what another maker gives is a maker:
        // round after round until no new one is found.
        loop {
            let mut found = Vec::new();
            for f in 0..self.funcs.len() as u32 {
                if returns[f as usize].is_empty() || self.makers.contains_key(&f) {
                    continue;
                }
                if let Some(m) = self.made_by(f, &returns[f as usize]) {
                    found.push((f, m));
                }
            }
            if found.is_empty() {
                break;
            }
            self.makers.extend(found);
        }
        if self.makers.is_empty() {
            return;
        }
        let known: HashSet<u32> = self.gui.iter().map(|g| g.1).collect();
        let mut more: Vec<(u32, u32)> = Vec::new();
        for c in &self.calls {
            if c.kind != CallKind::Call || !self.makers.contains_key(&c.callee) {
                continue;
            }
            let Some(si) = self.stmt_at(c.line) else {
                continue;
            };
            let st = &self.stmts[si];
            let Some(&(p, _)) = writes_of(st).first() else {
                continue;
            };
            let j = skip_index(st, p + 1);
            if st.is_op(j, "=")
                && st.is(j + 1, K::Ident, &self.funcs[c.callee as usize].name)
                && st.is_op(j + 2, "(")
                && !known.contains(&(si as u32))
                && let Some(var) = self.find_var(st.t(p))
            {
                more.push((var, si as u32));
            }
        }
        self.gui.extend(more);
        self.gui.sort_by_key(|g| g.1);
        self.gui.dedup();
    }

    /// What function `f` gives back, when that is a window or a control.
    fn made_by(&self, f: u32, returns: &[(usize, usize)]) -> Option<Maker> {
        let (a, b) = self.body(f);
        let params = params_of(&self.funcs[f as usize].params);
        let mut out: Option<Maker> = None;
        for &(si, from) in returns {
            let st = &self.stmts[si];
            let n = st.toks.len();
            // The way out of a failure: nothing, a number, a text.
            if plain_value(st, from, n) {
                continue;
            }
            // The calls that make what this Return gives: (statement, name).
            let mut calls: Vec<(usize, usize)> = Vec::new();
            if from + 1 == n && st.toks[from].k == K::Var {
                // `Return $RET`: every line of the function that gives the
                // variable a value must give it a creation.
                let var = self.find_var(st.t(from));
                for k in a..b {
                    let s = &self.stmts[k];
                    for (p, _) in writes_of(s) {
                        if self.find_var(s.t(p)) != var {
                            continue;
                        }
                        if !s.is_op(p + 1, "=") {
                            // `Local $RET` gives no value; `$RET[..] =`
                            // and `$RET &=` give another kind of value.
                            if s.toks.get(p + 1).is_none_or(|_| s.is_op(p + 1, ",")) {
                                continue;
                            }
                            return None;
                        }
                        let end = item_end(s, p + 2);
                        if plain_value(s, p + 2, end) {
                            continue;
                        }
                        calls.push((k, whole_call(s, p + 2, end)?));
                    }
                }
                if calls.is_empty() {
                    return None;
                }
            } else {
                calls.push((si, whole_call(st, from, n)?));
            }
            for (k, at) in calls {
                let s = &self.stmts[k];
                let made = self.maker(s.t(at))?;
                // The text of the control: the parameter of this function
                // that is handed on as the text.
                let text = made
                    .text
                    .and_then(|t| arg_ranges(s, at).get(t).copied())
                    .filter(|&(x, y)| x + 1 == y && s.toks[x].k == K::Var)
                    .and_then(|(x, _)| {
                        let name = &s.t(x)[1..];
                        params
                            .iter()
                            .position(|q| q.name.eq_ignore_ascii_case(name))
                    });
                let new = Maker {
                    kind: made.kind,
                    text,
                };
                match &mut out {
                    None => out = Some(new),
                    Some(o) if o.kind == new.kind => {
                        if o.text != new.text {
                            o.text = None;
                        }
                    }
                    _ => return None,
                }
            }
        }
        out
    }

    pub fn find_func(&self, name: &str) -> Option<u32> {
        let key = name.trim().trim_end_matches("()").to_ascii_uppercase();
        self.func_by_name.get(&key).copied()
    }

    pub fn find_var(&self, name: &str) -> Option<u32> {
        let key = name.trim().trim_start_matches('$').to_ascii_uppercase();
        self.var_ids.get(&key).copied()
    }

    pub fn is_own(&self, f: u32) -> bool {
        self.funcs[f as usize].start >= self.own_from
    }

    /// Is this use of a variable inside `func` a use of the global?
    pub fn is_global_use(&self, r: &VarRef) -> bool {
        self.globals.contains(&r.var) && !self.is_local_at(r.func, r.var, r.line)
    }

    /// Does the name mean a local variable of `func` at this line?
    pub fn is_local_at(&self, func: Option<u32>, var: u32, line: u32) -> bool {
        func.and_then(|f| self.locals.get(&(f, var)))
            .is_some_and(|&declared| line >= declared)
    }

    fn var_id(&mut self, raw: &str) -> u32 {
        let key = raw.trim_start_matches('$').to_ascii_uppercase();
        if let Some(&id) = self.var_ids.get(&key) {
            return id;
        }
        let id = self.var_names.len() as u32;
        self.var_names.push(key.clone());
        self.var_ids.insert(key, id);
        id
    }

    /// Pass 1: statements and function ranges.
    fn read_stmts(&mut self) {
        let last = self.lines.len();
        self.func_of_line = vec![u32::MAX; last + 1];
        let mut open: Option<u32> = None;
        // `#cs` ... `#ce` blocks can stand inside one another.
        let mut comment_depth = 0u32;
        let mut n = 1;
        while n < last {
            let first = n;
            let trimmed = self.lines[n].trim();
            n += 1;
            if trimmed.starts_with('#') {
                let word = trimmed.split_whitespace().next().unwrap_or("");
                let rest = trimmed[word.len()..].trim();
                let word = word.to_ascii_uppercase();
                if word == "#CS" || word == "#COMMENTS-START" {
                    comment_depth += 1;
                } else if word == "#CE" || word == "#COMMENTS-END" {
                    comment_depth = comment_depth.saturating_sub(1);
                } else if comment_depth == 0 && word == START_REGISTER {
                    let name = if rest.starts_with(['"', '\'']) {
                        unquote(rest)
                    } else {
                        rest.to_string()
                    };
                    self.start_registers
                        .push((first as u32, name.trim().to_ascii_uppercase()));
                }
                continue;
            }
            if comment_depth > 0 || trimmed.is_empty() {
                continue;
            }
            let (mut toks, cut) = tokenize(trimmed);
            let mut text = trimmed[..cut].trim_end().to_string();
            // A line ending in ` _` goes on in the next line.
            while let Some(t) = toks.last() {
                let tail = &text[t.s as usize..t.e as usize];
                let spaced = t.s == 0 || text.as_bytes()[t.s as usize - 1].is_ascii_whitespace();
                if !(t.k == K::Ident && tail == "_" && spaced && n < last) {
                    break;
                }
                text.truncate(t.s as usize);
                text.push_str(self.lines[n].trim());
                n += 1;
                let (t2, cut2) = tokenize(&text);
                text.truncate(cut2);
                toks = t2;
            }
            if toks.is_empty() {
                continue;
            }
            let mut st = Stmt {
                line: first as u32,
                text,
                toks,
                func: open,
            };
            let mut head = st.head();
            let mut name_at = 1;
            if head == "VOLATILE" && st.is(1, K::Ident, "FUNC") {
                head = "FUNC".to_string();
                name_at = 2;
            }
            if head == "FUNC" && st.toks.len() > name_at && st.toks[name_at].k == K::Ident {
                let id = self.funcs.len() as u32;
                let name = st.t(name_at).to_ascii_uppercase();
                let params = match (st.text.find('('), st.text.rfind(')')) {
                    (Some(a), Some(b)) if b > a => st.text[a + 1..b].trim().to_string(),
                    _ => String::new(),
                };
                self.func_by_name.entry(name.clone()).or_insert(id);
                self.funcs.push(Func {
                    name,
                    start: first as u32,
                    end: first as u32,
                    params,
                    stmts: (self.stmts.len() as u32, self.stmts.len() as u32 + 1),
                });
                open = Some(id);
                st.func = open;
            } else if head == "ENDFUNC" {
                if let Some(id) = open {
                    let f = &mut self.funcs[id as usize];
                    f.end = (n - 1) as u32;
                    f.stmts.1 = self.stmts.len() as u32 + 1;
                }
                open = None;
            }
            self.stmts.push(st);
        }
        // A function without EndFunc runs to the end of the file.
        if let Some(id) = open {
            let f = &mut self.funcs[id as usize];
            f.end = (last - 1) as u32;
            f.stmts.1 = self.stmts.len() as u32;
        }
        for (id, f) in self.funcs.iter().enumerate() {
            for l in f.start..=f.end {
                self.func_of_line[l as usize] = id as u32;
            }
        }
    }

    /// Pass 2: calls, variable uses, strings, GUI creations.
    fn read_uses(&mut self) {
        let stmts = std::mem::take(&mut self.stmts);
        let mut upper = String::new();
        for (si, st) in stmts.iter().enumerate() {
            let n = st.toks.len();
            let is_decl = st
                .func
                .is_some_and(|f| self.funcs[f as usize].start == st.line)
                && matches!(st.head().as_str(), "FUNC" | "VOLATILE");
            let writes = if is_decl { Vec::new() } else { writes_of(st) };
            // The innermost call each open bracket belongs to.
            let mut stack: Vec<Option<usize>> = Vec::new();
            for i in 0..n {
                let tok = st.toks[i];
                match tok.k {
                    K::Op => match st.t(i) {
                        "(" => {
                            let prev = (i > 0 && st.toks[i - 1].k == K::Ident).then(|| i - 1);
                            stack.push(prev);
                        }
                        ")" => {
                            stack.pop();
                        }
                        _ => {}
                    },
                    K::Ident => {
                        if is_decl && i <= 1 {
                            continue;
                        }
                        if i > 0 && st.is_op(i - 1, ".") {
                            continue;
                        }
                        upper.clear();
                        upper.extend(st.t(i).chars().map(|c| c.to_ascii_uppercase()));
                        if let Some(&callee) = self.func_by_name.get(upper.as_str()) {
                            let (kind, via) = if st.is_op(i + 1, "(") {
                                (CallKind::Call, String::new())
                            } else {
                                // The bare name: the function as a value, as
                                // in `HotKeySet("^k", KEYPROC1)`.
                                let via = enclosing_call(st, &stack);
                                if is_registrar(&via) {
                                    (CallKind::ByName, via)
                                } else {
                                    (CallKind::ByRef, via)
                                }
                            };
                            self.calls.push(CallSite {
                                line: st.line,
                                caller: st.func,
                                callee,
                                kind,
                                via,
                                at: (si as u32, i as u32),
                            });
                        }
                    }
                    K::Str => {
                        let val = st.str_val(i);
                        let word = val.trim();
                        if !word.is_empty() && word.bytes().all(is_id) {
                            upper.clear();
                            upper.extend(word.chars().map(|c| c.to_ascii_uppercase()));
                            if let Some(&callee) = self.func_by_name.get(upper.as_str()) {
                                let via = enclosing_call(st, &stack);
                                self.calls.push(CallSite {
                                    line: st.line,
                                    caller: st.func,
                                    callee,
                                    kind: if is_registrar(&via) {
                                        CallKind::ByName
                                    } else {
                                        CallKind::ByNameMaybe
                                    },
                                    via,
                                    at: (si as u32, i as u32),
                                });
                            }
                        }
                        self.strings.push(StrLit {
                            line: st.line,
                            text: val,
                        });
                    }
                    K::Var => {
                        let var = self.var_id(st.t(i));
                        if is_decl {
                            // The name of a parameter stands at the start of
                            // its item; a name in a default value is read
                            // there: `Func F($A, $B = $G_SIZE)`.
                            let named = stack.len() == 1
                                && i > 0
                                && (st.is_op(i - 1, "(")
                                    || st.is_op(i - 1, ",")
                                    || st.is(i - 1, K::Ident, "BYREF")
                                    || st.is(i - 1, K::Ident, "CONST"));
                            if named {
                                if let Some(f) = st.func {
                                    self.locals.entry((f, var)).or_insert(st.line);
                                }
                            } else {
                                self.refs.push(VarRef {
                                    var,
                                    line: st.line,
                                    func: st.func,
                                    write: false,
                                    decl: Decl::None,
                                    sets: false,
                                });
                            }
                            continue;
                        }
                        let w = writes.iter().find(|(p, _)| *p == i);
                        let decl = w.map_or(Decl::None, |(_, d)| *d);
                        match (decl, st.func) {
                            (Decl::Global, _) => {
                                self.globals.insert(var);
                            }
                            (_, None) if w.is_some() => {
                                self.globals.insert(var);
                            }
                            (Decl::Local, Some(f)) => {
                                self.locals.entry((f, var)).or_insert(st.line);
                            }
                            _ => {}
                        }
                        let sets = match w {
                            Some(_) if decl == Decl::None => true,
                            Some(&(p, _)) => {
                                let j = skip_index(st, p + 1);
                                j != p + 1
                                    || st.is_op(j, "=")
                                    || (0..p).any(|k| st.is(k, K::Ident, "ENUM"))
                            }
                            None => false,
                        };
                        self.refs.push(VarRef {
                            var,
                            line: st.line,
                            func: st.func,
                            write: w.is_some(),
                            decl,
                            sets,
                        });
                    }
                    _ => {}
                }
            }
            // `$X = GUICtrlCreate...(` with or without a declaring word.
            if let Some(&(p, _)) = writes.first() {
                let mut j = p + 1;
                while j < n && !(st.toks[j].k == K::Op && ASSIGN_OPS.contains(&st.t(j))) {
                    j += 1;
                }
                if j + 2 < n
                    && st.toks[j + 1].k == K::Ident
                    && st.is_op(j + 2, "(")
                    && is_gui_create(&st.t(j + 1).to_ascii_uppercase())
                {
                    let var = self.var_id(st.t(p));
                    self.gui.push((var, si as u32));
                }
            }
        }
        self.stmts = stmts;
        for (line, name) in std::mem::take(&mut self.start_registers) {
            if let Some(&callee) = self.func_by_name.get(&name) {
                self.calls.push(CallSite {
                    line,
                    caller: None,
                    callee,
                    kind: CallKind::ByName,
                    via: crate::takes::START_REGISTER.to_string(),
                    at: (u32::MAX, 0),
                });
            }
        }
        // In line order: the outline looks calls up by line.
        self.calls.sort_by_key(|c| c.line);
    }

    /// The program's own code starts where the libraries end. Every library
    /// function has a name beginning with `_`, so the libraries end with the
    /// last function before the first name that does not.
    fn guess_own_from(&self) -> u32 {
        let first_own = self.funcs.iter().position(|f| !f.name.starts_with('_'));
        match first_own {
            Some(0) | None => 1,
            Some(i) => self.funcs[i - 1].end + 1,
        }
    }

    /// The statement that starts at this line, or the last one before it.
    pub fn stmt_at(&self, line: u32) -> Option<usize> {
        let i = self.stmts.partition_point(|s| s.line <= line);
        (i > 0).then(|| i - 1)
    }

    /// The statements of a function without its `Func` and `EndFunc` lines,
    /// as a range of statement numbers.
    pub fn body(&self, f: u32) -> (usize, usize) {
        let f = &self.funcs[f as usize];
        let (a, b) = (f.stmts.0 as usize + 1, f.stmts.1 as usize);
        let b = if b > a && self.stmts[b - 1].head() == "ENDFUNC" {
            b - 1
        } else {
            b
        };
        (a.min(b), b)
    }

    /// The arguments of the call whose name token is `name_at`, as text.
    pub fn call_args(st: &Stmt, name_at: usize) -> Vec<String> {
        let mut args = Vec::new();
        let mut depth = 0i32;
        let mut from: Option<usize> = None;
        for i in name_at + 1..st.toks.len() {
            let t = st.toks[i];
            let txt = st.t(i);
            if t.k == K::Op && (txt == "(" || txt == "[") {
                depth += 1;
                if depth == 1 {
                    from = Some(t.e as usize);
                    continue;
                }
            } else if t.k == K::Op && (txt == ")" || txt == "]") {
                depth -= 1;
                if depth == 0 {
                    if let Some(a) = from {
                        let arg = st.text[a..t.s as usize].trim();
                        if !(arg.is_empty() && args.is_empty()) {
                            args.push(arg.to_string());
                        }
                    }
                    break;
                }
            } else if t.k == K::Op && txt == "," && depth == 1 {
                if let Some(a) = from {
                    args.push(st.text[a..t.s as usize].trim().to_string());
                }
                from = Some(t.e as usize);
            }
        }
        args
    }
}

fn split_number(line: &str) -> Option<(usize, &str)> {
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 || digits > 7 {
        return None;
    }
    let rest = line[digits..].strip_prefix(':')?;
    let n = line[..digits].parse().ok()?;
    Some((n, rest.strip_prefix(' ').unwrap_or(rest)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"Global $G_BASE = "1400000000", $G_OTHER
Global $BTN = GUICtrlCreateButton("Save; now", 10, 20, 80, 25)
Func ALPHA($A, ByRef $B)
Local $X = "a;b" ; a comment with BETA(
$G_BASE = $A & _
  BETA($X)
If $A Then $G_OTHER &= 'it''s'
GUICtrlSetOnEvent($BTN, "beta")
AdlibRegister("Gamma", 250)
$X = MsgBox(0, "Beta", "text")
EndFunc
#cs
Func HIDDEN()
EndFunc
#ce
Func BETA($P = 1)
Local $G_BASE = 2
Return $G_BASE + $G_OTHER
EndFunc
func gamma()
ALPHA(1, 2)
$H = BETA
HotKeySet("^k", Beta)
EndFunc
#OnAutoItStartRegister "Alpha"
#cs
#cs
#ce
Func STILLHIDDEN()
EndFunc
#ce
Enum $E_ONE, $E_TWO
Func DELTA()
Dim $G_OTHER = 3
Const $E_ONE = 9
$E_TWO = 1
$NEWLOCAL = 1
EndFunc
"#;

    fn ix() -> Index {
        Index::parse(SAMPLE)
    }

    #[test]
    fn function_ranges() {
        let ix = ix();
        let got: Vec<_> = ix
            .funcs
            .iter()
            .map(|f| (f.name.as_str(), f.start, f.end))
            .collect();
        assert_eq!(
            got,
            [
                ("ALPHA", 3, 11),
                ("BETA", 16, 19),
                ("GAMMA", 20, 24),
                ("DELTA", 33, 38)
            ],
            "functions inside #cs blocks, also nested ones, are no functions"
        );
        assert_eq!(ix.funcs[0].params, "$A, ByRef $B");
        assert_eq!(ix.func_at(5), Some(0));
        assert_eq!(ix.func_at(13), None, "a function inside #cs is no function");
        assert_eq!(ix.func_name_at(1), "<top level>");
    }

    #[test]
    fn semicolon_inside_a_string_is_no_comment() {
        let ix = ix();
        assert!(ix.strings.iter().any(|s| s.line == 4 && s.text == "a;b"));
        assert!(ix.strings.iter().any(|s| s.text == "Save; now"));
        // The call in the comment is not a call.
        assert!(!ix.calls.iter().any(|c| c.line == 4));
        assert!(ix.strings.iter().any(|s| s.text == "it's"));
    }

    #[test]
    fn continuation_lines_are_one_statement() {
        let ix = ix();
        let st = ix.stmts.iter().find(|s| s.line == 5).unwrap();
        assert_eq!(st.text, "$G_BASE = $A & BETA($X)");
        let call = ix.calls.iter().find(|c| c.line == 5).unwrap();
        assert_eq!(ix.funcs[call.callee as usize].name, "BETA");
        assert_eq!(call.kind, CallKind::Call);
        assert!(!ix.stmts.iter().any(|s| s.line == 6));
    }

    #[test]
    fn callers_by_name_and_by_reference() {
        let ix = ix();
        let beta = ix.find_func("beta").unwrap();
        let kinds: Vec<_> = ix
            .calls
            .iter()
            .filter(|c| c.callee == beta)
            .map(|c| (c.line, c.kind, c.via.as_str()))
            .collect();
        assert_eq!(
            kinds,
            [
                (5, CallKind::Call, ""),
                (8, CallKind::ByName, "GUICtrlSetOnEvent"),
                (10, CallKind::ByNameMaybe, "MsgBox"),
                (22, CallKind::ByRef, ""),
                (23, CallKind::ByName, "HotKeySet"),
            ]
        );
        let alpha = ix.find_func("ALPHA").unwrap();
        let kinds: Vec<_> = ix
            .calls
            .iter()
            .filter(|c| c.callee == alpha)
            .map(|c| (c.line, c.kind, c.via.as_str()))
            .collect();
        assert_eq!(
            kinds,
            [
                (21, CallKind::Call, ""),
                (25, CallKind::ByName, "#OnAutoItStartRegister"),
            ]
        );
        let gamma = ix.find_func("GAMMA").unwrap();
        let c = ix.calls.iter().find(|c| c.callee == gamma).unwrap();
        assert_eq!(
            (c.line, c.kind, c.via.as_str()),
            (9, CallKind::ByName, "AdlibRegister")
        );
    }

    #[test]
    fn global_writers_and_readers() {
        let ix = ix();
        let base = ix.find_var("$g_base").unwrap();
        let uses: Vec<_> = ix
            .refs
            .iter()
            .filter(|r| r.var == base && ix.is_global_use(r))
            .map(|r| (r.line, r.write))
            .collect();
        // BETA has a Local of the same name: its uses are not the global.
        assert_eq!(uses, [(1, true), (5, true)]);
        let other = ix.find_var("G_OTHER").unwrap();
        let uses: Vec<_> = ix
            .refs
            .iter()
            .filter(|r| r.var == other && ix.is_global_use(r))
            .map(|r| (r.line, r.write))
            .collect();
        // `Dim` in a function uses the global when there is one.
        assert_eq!(uses, [(1, true), (7, true), (18, false), (34, true)]);
        // `Enum` without a scope word behaves like `Dim`: global at the top
        // level; in a function the global of that name is meant.
        let e_one = ix.find_var("E_ONE").unwrap();
        let uses: Vec<_> = ix
            .refs
            .iter()
            .filter(|r| r.var == e_one && ix.is_global_use(r))
            .map(|r| (r.line, r.write))
            .collect();
        assert_eq!(uses, [(32, true), (35, true)]);
        // A name assigned in a function with no declaration is a local,
        // unless a global of that name exists (AutoIt help, Variables).
        assert!(ix.globals.contains(&ix.find_var("E_TWO").unwrap()));
        assert!(!ix.globals.contains(&ix.find_var("NEWLOCAL").unwrap()));
        // Parameters are local.
        assert!(!ix.globals.contains(&ix.find_var("A").unwrap()));
    }

    /// Six ways a line writes or declares a variable, and a call that
    /// stands in a default value: each was checked against the real
    /// original by an independent reading.
    #[test]
    fn six_ways_to_write_a_variable() {
        let ix = Index::parse(concat!(
            "Global $G_A, $G_ARR[3], $G_C\n",
            "Func TRANSLATE($T)\n",
            "Return $T\n",
            "EndFunc\n",
            "Func DEFSAVE($MSG = TRANSLATE(\"Saving...\"))\n",
            "$G_ARR[1] = 5\n",
            "If $MSG Then $G_A = 1\n",
            "Global $G_NEW = 2\n",
            "Dim $G_C = 3\n",
            "Dim $NOTGLOBAL = 4\n",
            "Static $S_COUNT = 0\n",
            "EndFunc\n",
            "Func OTHER()\n",
            "$G_NEW = 7\n",
            "$S_COUNT = 1\n",
            "$NOTGLOBAL = 2\n",
            "EndFunc\n",
        ));
        let v = |n: &str| ix.find_var(n).unwrap();
        let f = |n: &str| ix.find_func(n);
        let writes = |n: &str| -> Vec<(u32, Decl)> {
            ix.refs
                .iter()
                .filter(|r| r.var == v(n) && r.write && ix.is_global_use(r))
                .map(|r| (r.line, r.decl))
                .collect()
        };
        // A call inside a default parameter value is a call by that function.
        let c = ix.calls.iter().find(|c| c.line == 5).unwrap();
        assert_eq!(
            (c.callee, c.caller, c.kind),
            (f("TRANSLATE").unwrap(), f("DEFSAVE"), CallKind::Call)
        );
        // 1. A write to an element of an array writes the array.
        assert_eq!(writes("G_ARR"), [(1, Decl::Global), (6, Decl::None)]);
        // 2. `If .. Then $X = ..` on one line writes.
        assert_eq!(writes("G_A"), [(1, Decl::Global), (7, Decl::None)]);
        // 3. `Global` inside a function makes a global; another function
        // writes that global.
        assert_eq!(writes("G_NEW"), [(8, Decl::Global), (14, Decl::None)]);
        // 4. `Dim` inside a function takes the global when there is one ...
        assert_eq!(writes("G_C"), [(1, Decl::Global), (9, Decl::Dim)]);
        // 5. ... and makes a local when there is none.
        assert!(!ix.globals.contains(&v("NOTGLOBAL")));
        // 6. `Static` is a local of its function; the same name in another
        // function is that function's own.
        assert!(!ix.globals.contains(&v("S_COUNT")));
        assert!(ix.is_local_at(f("DEFSAVE"), v("S_COUNT"), 11));
        assert!(!ix.is_local_at(f("DEFSAVE"), v("S_COUNT"), 10));
        // A parameter with a default value is a local from the Func line on.
        assert!(ix.is_local_at(f("DEFSAVE"), v("MSG"), 5));
    }

    /// A global named in a default value is read there, and stays the
    /// global inside the function; an earlier parameter named there is the
    /// parameter.
    #[test]
    fn a_default_value_reads_the_global() {
        let ix = Index::parse(concat!(
            "Global $G_SIZE = 5, $G_LIST[3]\n",
            "Func F($A, $B = $G_SIZE, ByRef $C = $G_LIST[0], $D = $A + G($G_SIZE, $A))\n",
            "Return $G_SIZE + $B\n",
            "EndFunc\n",
            "Func G($X, $Y)\n",
            "Return $X\n",
            "EndFunc\n",
        ));
        let v = |n: &str| ix.find_var(n).unwrap();
        let f = ix.find_func("F");
        let reads = |n: &str| -> Vec<u32> {
            ix.refs
                .iter()
                .filter(|r| r.var == v(n) && !r.write && ix.is_global_use(r))
                .map(|r| r.line)
                .collect()
        };
        assert_eq!(reads("G_SIZE"), [2, 2, 3]);
        assert_eq!(reads("G_LIST"), [2]);
        assert!(!ix.is_local_at(f, v("G_SIZE"), 3));
        for p in ["A", "B", "C", "D"] {
            assert!(ix.is_local_at(f, v(p), 2), "{p}");
        }
        // `$A` in the default value of `$D` is the parameter: one use, local.
        let a: Vec<_> = ix.refs.iter().filter(|r| r.var == v("A")).collect();
        assert_eq!(a.len(), 2);
        assert!(a.iter().all(|r| !ix.is_global_use(r)));
    }

    #[test]
    fn parameters_and_enum_values() {
        let ps = params_of("$A, ByRef $B, Const ByRef $C, $D = F(1, 2), ByRef Const $E, $F = $A");
        let got: Vec<(&str, bool, bool, bool)> = ps
            .iter()
            .map(|p| (p.name.as_str(), p.byref, p.constant, p.optional))
            .collect();
        assert_eq!(
            got,
            [
                ("A", false, false, false),
                ("B", true, false, false),
                ("C", true, true, false),
                ("D", false, false, true),
                ("E", true, true, false),
                ("F", false, false, true),
            ]
        );
        assert!(params_of("").is_empty());
        let values = |line: &str| -> Vec<String> {
            let ix = Index::parse(line);
            let e = enum_line(&ix.stmts[0]).unwrap();
            e.members.iter().map(|m| e.show(&m.1)).collect()
        };
        assert_eq!(values("Enum $A, $B, $C"), ["0", "1", "2"]);
        assert_eq!(values("Global Enum $A = 1, $B, $C"), ["1", "2", "3"]);
        assert_eq!(values("Enum Step *2 $A, $B, $C, $D"), ["1", "2", "4", "8"]);
        assert_eq!(values("Enum Step +5 $A, $B"), ["0", "5"]);
        assert_eq!(values("Enum Step -1 $A, $B"), ["0", "-1"]);
        assert_eq!(
            values("Enum $A, $B = 10, $C, $D = + -2, $E"),
            ["0", "10", "11", "-2", "-1"]
        );
        // A start that is no number is shown as written.
        assert_eq!(
            values("Local Enum $I = $COUNT, $J, $K"),
            ["$COUNT", "$COUNT + 1", "$COUNT + 2"]
        );
        let ix = Index::parse("Global $A = 1, $B\nFor $I = 0 To 5\n");
        assert!(enum_line(&ix.stmts[0]).is_none());
        // The arguments of a call, as token ranges.
        let ix = Index::parse("$X = F($A, G(1, 2), $B[3]) + H()\n");
        let st = &ix.stmts[0];
        let texts: Vec<&str> = arg_ranges(st, 2)
            .iter()
            .map(|&(a, b)| text_of(st, a, b))
            .collect();
        assert_eq!(texts, ["$A", "G(1, 2)", "$B[3]"]);
        let h = (0..st.toks.len())
            .find(|&i| st.is(i, K::Ident, "H"))
            .unwrap();
        assert!(arg_ranges(st, h).is_empty());
        assert_eq!(ix.stmt_at(1), Some(0));
    }

    #[test]
    fn gui_control_variable() {
        let ix = ix();
        let btn = ix.find_var("BTN").unwrap();
        let (_, si) = ix.gui.iter().find(|(v, _)| *v == btn).unwrap();
        let st = &ix.stmts[*si as usize];
        let at = (0..st.toks.len())
            .find(|&i| st.is(i, K::Ident, "GUICtrlCreateButton"))
            .unwrap();
        assert_eq!(
            Index::call_args(st, at),
            ["\"Save; now\"", "10", "20", "80", "25"]
        );
    }

    #[test]
    fn numbered_copy_keeps_its_numbers() {
        let ix = Index::parse("500: Func ONE()\n501: Return 1\n502: EndFunc\n");
        assert_eq!((ix.funcs[0].start, ix.funcs[0].end), (500, 502));
        assert_eq!(ix.last_line(), 502);
        // A part of the file: what stands before its first line is not its
        // own code, so a number there is no citation by itself.
        assert_eq!(ix.own_from, 500);
        assert_eq!(Index::parse("Func ONE()\nEndFunc\n").own_from, 1);
    }
}
