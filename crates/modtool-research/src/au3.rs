//! Reads an AutoIt source file into an index: functions, calls, variables,
//! string literals. Names are matched without regard to case.

use std::collections::{HashMap, HashSet};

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

fn is_id(c: u8) -> bool {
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
    for t in &toks {
        let s = &text[t.s as usize..t.e as usize];
        match t.k {
            K::Op if s == "(" || s == "[" => depth += 1,
            K::Op if s == ")" || s == "]" => depth -= 1,
            K::Op if s == "," && depth == 0 => {
                out.extend(cur.take());
                byref = false;
            }
            K::Op if s == "=" && depth == 0 => {
                if let Some(p) = cur.as_mut() {
                    p.optional = true;
                }
            }
            K::Ident if depth == 0 && cur.is_none() && s.eq_ignore_ascii_case("ByRef") => {
                byref = true;
            }
            K::Var if depth == 0 && cur.is_none() => {
                cur = Some(Param {
                    name: s[1..].to_ascii_uppercase(),
                    byref,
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
    /// For by-name uses: the call the string stands in.
    pub via: String,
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
    /// (variable, statement) where a GUI creation is assigned to a variable.
    pub gui: Vec<(u32, u32)>,
    /// First line of the program's own code; before it stand the libraries.
    pub own_from: u32,
    /// `#OnAutoItStartRegister "NAME"` lines: (line, name).
    start_registers: Vec<(u32, String)>,
}

/// The built-in functions that take a user function, as a name in a string
/// or as the bare name. From the function list of the AutoIt help
/// (<https://www.autoitscript.com/autoit3/docs/functions.htm>).
const REGISTRARS: &[&str] = &[
    "ADLIBREGISTER",
    "ADLIBUNREGISTER",
    "CALL",
    "DLLCALLBACKREGISTER",
    "EXECUTE",
    "FUNCNAME",
    "GUICTRLREGISTERLISTVIEWSORT",
    "GUICTRLSETONEVENT",
    "GUIREGISTERMSG",
    "GUISETONEVENT",
    "HOTKEYSET",
    "ISFUNC",
    "OBJEVENT",
    "ONAUTOITEXITREGISTER",
    "ONAUTOITEXITUNREGISTER",
    "TRAYITEMSETONEVENT",
    "TRAYSETONEVENT",
];

/// The directive that names a function to run at the start.
const START_REGISTER: &str = "#ONAUTOITSTARTREGISTER";

fn is_registrar(name: &str) -> bool {
    REGISTRARS.iter().any(|r| name.eq_ignore_ascii_case(r))
}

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
            own_from: 1,
            start_registers: Vec::new(),
        };
        ix.read_stmts();
        ix.read_uses();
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
                            if let Some(f) = st.func {
                                self.locals.entry((f, var)).or_insert(st.line);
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
                        self.refs.push(VarRef {
                            var,
                            line: st.line,
                            func: st.func,
                            write: w.is_some(),
                            decl,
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
                    via: "#OnAutoItStartRegister".to_string(),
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
