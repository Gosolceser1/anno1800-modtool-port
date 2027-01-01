//! Which texts of the original name a function that can run through them.
//!
//! A text that equals the name of a function is a call by name only where
//! the program really takes a function:
//!
//! - as the function argument of a built-in that runs what it is handed
//!   (`TAKERS`, from the function list of the AutoIt help,
//!   <https://www.autoitscript.com/autoit3/docs/functions.htm>);
//! - handed to a parameter of a function of the file that does such a thing
//!   with it: hands it to one of those built-ins, calls it (`$P(..)`), asks
//!   `IsFunc` or `FuncName` about it, or hands it on to such a parameter of
//!   another function;
//! - given to a variable that is used in one of these ways, also as the
//!   default value of such a parameter.
//!
//! Everywhere else the text is a text: the name of a folder, of a field of
//! a structure, of a function in a DLL.

use std::collections::HashMap;

use crate::au3::{
    ASSIGN_OPS, CallKind, CallSite, Decl, Index, K, Stmt, arg_ranges, closing, is_id, item_end,
    params_of, skip_index, writes_of,
};

/// The built-ins that run the function they are handed: the name, and
/// which argument (counted from 0) is the function.
pub const TAKERS: &[(&str, usize)] = &[
    ("AdlibRegister", 0),
    ("Call", 0),
    ("DllCallbackRegister", 0),
    ("Execute", 0),
    ("GUICtrlRegisterListViewSort", 1),
    ("GUICtrlSetOnEvent", 1),
    ("GUIRegisterMsg", 1),
    ("GUISetOnEvent", 1),
    ("HotKeySet", 1),
    ("ObjEvent", 1),
    ("OnAutoItExitRegister", 0),
    ("TrayItemSetOnEvent", 1),
    ("TraySetOnEvent", 1),
];

/// The built-ins that are handed a function and do not run it.
pub const NAMERS: &[&str] = &[
    "AdlibUnRegister",
    "OnAutoItExitUnRegister",
    "IsFunc",
    "FuncName",
];

/// The directive that names a function to run at the start.
pub const START_REGISTER: &str = "#OnAutoItStartRegister";

fn taker(name: &str) -> Option<(&'static str, usize)> {
    TAKERS
        .iter()
        .find(|t| name.eq_ignore_ascii_case(t.0))
        .copied()
}

fn namer(name: &str) -> Option<&'static str> {
    NAMERS
        .iter()
        .find(|n| name.eq_ignore_ascii_case(n))
        .copied()
}

/// Is this a built-in that is handed a function, to run it or not?
pub fn is_registrar(name: &str) -> bool {
    taker(name).is_some() || namer(name).is_some()
}

/// Does a name handed to this built-in not make the function run?
pub fn only_names(name: &str) -> bool {
    namer(name).is_some()
}

/// A variable that takes a function: where it lives (a function, or None
/// for a global), and whether the function is the variable itself or an
/// element of it (`$A[..]`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct Key {
    scope: Option<u32>,
    var: u32,
    elem: bool,
}

#[derive(Clone, Copy)]
enum How {
    /// Handed to a built-in that runs it.
    Builtin(&'static str),
    /// `IsFunc($P)`, `FuncName($P)`.
    Asked(&'static str),
    /// `$P(..)`.
    Called,
    /// Handed to this parameter of a function of the file.
    Param(Key),
    /// Given to this variable.
    Var(Key),
}

#[derive(Clone, Copy)]
struct Why {
    line: u32,
    how: How,
}

/// What a chain of reasons ends in.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Root {
    Builtin,
    Asked,
    Called,
}

/// A variable of the file that takes a function: a parameter, a local
/// variable, a global.
pub struct Taker {
    /// The function it belongs to; None for a global.
    pub func: Option<u32>,
    /// Its name, with the `$`; `$A[..]` when an element of it is the
    /// function.
    pub var: String,
    /// Which parameter of the function it is, counted from 0.
    pub param: Option<usize>,
    /// How that is known: "NMAIN hands $EP to Call (38261)".
    pub why: String,
}

/// A place where a function is taken and the source does not spell out its
/// name: the name comes out of a call, or is put together.
pub struct Unread {
    pub line: u32,
    pub what: String,
}

/// One operand a value may be.
#[derive(Clone, Copy)]
enum Item {
    /// A variable alone.
    Whole(usize),
    /// An element of a variable: `$A[..]`.
    Elem(usize),
    /// A text.
    Text(usize),
    /// A bare word.
    Name(usize),
}

/// Why the source does not spell a value out.
#[derive(Clone)]
enum Bad {
    /// It comes out of a call of this name.
    Call(String),
    /// It comes out of this object: `$O.x`, `$O(..)`.
    Object(String),
    /// It is put together with `&`.
    Joined,
    /// It is an array taken out of an element of this array.
    Nested(String),
    /// Said as it is.
    Other(&'static str),
}

/// What a value is: the operands it may be, each with whether it stands in
/// an array literal `[a, b]`, and what of it is not spelled out.
#[derive(Default)]
struct Parts {
    items: Vec<(Item, bool)>,
    bad: Vec<Bad>,
}

/// Reads the value in the tokens `[a, b)`. A value is one operand: a
/// text, a bare name, a variable, an element of one, `FuncName(x)`, either
/// side of `c ? x : y`, or the items of an array literal. What is
/// calculated (`$A + 1`, `$A = $B`) is a number and names no function.
fn parts(st: &Stmt, a: usize, b: usize, lit: bool, out: &mut Parts) {
    let b = b.min(st.toks.len());
    let (mut a, mut b) = (a, b);
    while b > a + 1 && st.is_op(a, "(") && closing(st, a) == Some(b - 1) {
        a += 1;
        b -= 1;
    }
    if a >= b {
        return;
    }
    let mut depth = 0i32;
    let (mut ask, mut colon, mut joined, mut calculated) = (None, None, false, false);
    for i in a..b {
        match st.toks[i].k {
            K::Op => match st.t(i) {
                "(" | "[" => depth += 1,
                ")" | "]" => depth -= 1,
                _ if depth != 0 => {}
                "?" if ask.is_none() => ask = Some(i),
                ":" if ask.is_some() && colon.is_none() => colon = Some(i),
                "&" => joined = true,
                "." | "," | "?" | ":" => {}
                _ => calculated = true,
            },
            K::Ident if depth == 0 => {
                let w = st.t(i);
                if ["And", "Or", "Not"]
                    .iter()
                    .any(|k| w.eq_ignore_ascii_case(k))
                {
                    calculated = true;
                }
            }
            _ => {}
        }
    }
    if let (Some(q), Some(c)) = (ask, colon) {
        parts(st, q + 1, c, lit, out);
        parts(st, c + 1, b, lit, out);
        return;
    }
    if joined {
        out.bad.push(Bad::Joined);
        return;
    }
    if calculated {
        return;
    }
    if st.is_op(a, "[") && closing(st, a) == Some(b - 1) {
        let mut from = a + 1;
        let mut depth = 0i32;
        for i in a + 1..b {
            let end = i == b - 1;
            if st.toks[i].k == K::Op && !end {
                match st.t(i) {
                    "(" | "[" => depth += 1,
                    ")" | "]" => depth -= 1,
                    _ => {}
                }
            }
            if end || (depth == 0 && st.is_op(i, ",")) {
                parts(st, from, i, true, out);
                from = i + 1;
            }
        }
        return;
    }
    match st.toks[a].k {
        K::Str if a + 1 == b => out.items.push((Item::Text(a), lit)),
        K::Ident if a + 1 == b => out.items.push((Item::Name(a), lit)),
        K::Ident if st.is_op(a + 1, "(") => {
            let Some(close) = closing(st, a + 1) else {
                return;
            };
            if skip_index(st, close + 1) < b {
                return;
            }
            let name = st.t(a);
            if name.eq_ignore_ascii_case("FuncName") {
                parts(st, a + 2, close, lit, out);
            } else if !name.eq_ignore_ascii_case("IsFunc") {
                out.bad.push(Bad::Call(name.to_string()));
            }
        }
        K::Var => {
            let j = skip_index(st, a + 1);
            if j >= b {
                let item = if j > a + 1 {
                    Item::Elem(a)
                } else {
                    Item::Whole(a)
                };
                out.items.push((item, lit));
            } else if st.is_op(j, ".") || st.is_op(j, "(") {
                out.bad.push(Bad::Object(st.t(a).to_string()));
            }
        }
        _ => {}
    }
}

/// The `=` outside brackets in `[a, b)`: where a default value starts.
fn top_eq(st: &Stmt, a: usize, b: usize) -> Option<usize> {
    let mut depth = 0i32;
    for i in a..b {
        if st.toks[i].k != K::Op {
            continue;
        }
        match st.t(i) {
            "(" | "[" => depth += 1,
            ")" | "]" => depth -= 1,
            "=" if depth == 0 => return Some(i),
            _ => {}
        }
    }
    None
}

struct Work<'a> {
    ix: &'a Index,
    /// The variables of the parameters of a function, read when needed.
    params: HashMap<u32, Vec<u32>>,
    taken: HashMap<Key, Why>,
    queue: Vec<Key>,
    /// (statement, token) of a text or a bare name that names a function
    /// where one is taken.
    named: HashMap<(u32, u32), Why>,
    extra: Vec<CallSite>,
    /// (statement, first token of the value, what is not spelled out, why
    /// a function is taken there).
    unread: Vec<(u32, u32, Bad, Why)>,
}

impl Work<'_> {
    fn params(&mut self, f: u32) -> &[u32] {
        let ix = self.ix;
        self.params.entry(f).or_insert_with(|| {
            params_of(&ix.funcs[f as usize].params)
                .iter()
                .map(|p| ix.find_var(&p.name).unwrap_or(u32::MAX))
                .collect()
        })
    }

    /// Whose variable a name is at a statement.
    fn key(&self, st: &Stmt, var: u32, elem: bool) -> Key {
        let ix = self.ix;
        let local = st.func.is_some()
            && (!ix.globals.contains(&var) || ix.is_local_at(st.func, var, st.line));
        Key {
            scope: if local { st.func } else { None },
            var,
            elem,
        }
    }

    fn take(&mut self, key: Key, why: Why) {
        match self.taken.get_mut(&key) {
            None => {
                self.taken.insert(key, why);
                self.queue.push(key);
            }
            // The surest reason is kept: a built-in that runs it.
            Some(old) => {
                if matches!(why.how, How::Builtin(_)) && !matches!(old.how, How::Builtin(_)) {
                    *old = why;
                }
            }
        }
    }

    fn note(&mut self, si: usize, a: usize, bad: Bad, why: Why) {
        if !self
            .unread
            .iter()
            .any(|u| u.0 == si as u32 && u.1 == a as u32)
        {
            self.unread.push((si as u32, a as u32, bad, why));
        }
    }

    /// The value in the tokens `[a, b)` is taken as a function; with
    /// `array`, as an array whose elements are functions.
    fn mark(&mut self, si: usize, a: usize, b: usize, why: Why, array: bool) {
        let ix = self.ix;
        let st = &ix.stmts[si];
        let mut p = Parts::default();
        parts(st, a, b, false, &mut p);
        for bad in p.bad {
            self.note(si, a, bad, why);
        }
        for (item, lit) in p.items {
            // An array that is copied whole: its elements are the values.
            let copied = array && !lit;
            match item {
                Item::Whole(i) => {
                    if let Some(var) = ix.find_var(st.t(i)) {
                        let key = self.key(st, var, copied);
                        self.take(key, why);
                    }
                }
                Item::Elem(i) if copied => {
                    self.note(si, a, Bad::Nested(st.t(i).to_string()), why);
                }
                Item::Elem(i) => {
                    if let Some(var) = ix.find_var(st.t(i)) {
                        let key = self.key(st, var, true);
                        self.take(key, why);
                    }
                }
                Item::Text(i) => {
                    let val = st.str_val(i);
                    let word = val.trim();
                    if !word.is_empty() && word.bytes().all(is_id) && ix.find_func(word).is_some() {
                        self.named.entry((si as u32, i as u32)).or_insert(why);
                    }
                }
                Item::Name(i) => {
                    let bare = !(i > 0 && st.is_op(i - 1, "."));
                    if bare && ix.find_func(st.t(i)).is_some() {
                        self.named.entry((si as u32, i as u32)).or_insert(why);
                    }
                }
            }
        }
    }

    /// The places where a function is taken for sure: the built-ins, a
    /// variable that is called, a variable `IsFunc` is asked about.
    fn seeds(&mut self) {
        let ix = self.ix;
        for (si, st) in ix.stmts.iter().enumerate() {
            let n = st.toks.len();
            if n < 3 {
                continue;
            }
            let declares = st
                .func
                .is_some_and(|f| ix.funcs[f as usize].start == st.line)
                && matches!(st.head().as_str(), "FUNC" | "VOLATILE");
            if declares {
                continue;
            }
            for i in 0..n - 1 {
                match st.toks[i].k {
                    K::Ident if st.is_op(i + 1, "(") && !(i > 0 && st.is_op(i - 1, ".")) => {
                        let name = st.t(i);
                        if let Some((shown, pos)) = taker(name) {
                            let args = arg_ranges(st, i);
                            let why = Why {
                                line: st.line,
                                how: How::Builtin(shown),
                            };
                            match shown {
                                "ObjEvent" => self.obj_event(si, &args, why),
                                "Execute" => {
                                    if let Some(&(a, b)) = args.first() {
                                        self.executed(si, a, b, why);
                                    }
                                }
                                _ => {
                                    if let Some(&(a, b)) = args.get(pos) {
                                        self.mark(si, a, b, why, false);
                                    }
                                }
                            }
                        } else if let Some(shown @ ("IsFunc" | "FuncName")) = namer(name)
                            && let Some(&(a, b)) = arg_ranges(st, i).first()
                        {
                            let mut p = Parts::default();
                            parts(st, a, b, false, &mut p);
                            let why = Why {
                                line: st.line,
                                how: How::Asked(shown),
                            };
                            for (item, _) in p.items {
                                let (Item::Whole(j) | Item::Elem(j)) = item else {
                                    continue;
                                };
                                if let Some(var) = ix.find_var(st.t(j)) {
                                    let key = self.key(st, var, matches!(item, Item::Elem(_)));
                                    self.take(key, why);
                                }
                            }
                        }
                    }
                    K::Var if !(i > 0 && st.is_op(i - 1, ".")) => {
                        let j = skip_index(st, i + 1);
                        if st.is_op(j, "(")
                            && let Some(var) = ix.find_var(st.t(i))
                        {
                            let key = self.key(st, var, j > i + 1);
                            self.take(
                                key,
                                Why {
                                    line: st.line,
                                    how: How::Called,
                                },
                            );
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    /// `ObjEvent("AutoIt.Error", "NAME")` names one function;
    /// `ObjEvent($OBJECT, "Prefix_")` every function whose name starts with
    /// the prefix (AutoIt help, ObjEvent).
    fn obj_event(&mut self, si: usize, args: &[(usize, usize)], why: Why) {
        let ix = self.ix;
        let st = &ix.stmts[si];
        let Some(&(a, b)) = args.get(1) else {
            return;
        };
        let error = args.first().is_some_and(|&(x, y)| {
            x + 1 == y
                && st.toks[x].k == K::Str
                && st.str_val(x).eq_ignore_ascii_case("AutoIt.Error")
        });
        if error {
            self.mark(si, a, b, why, false);
            return;
        }
        if a + 1 != b || st.toks[a].k != K::Str {
            // A prefix in a variable: which functions it names is not told.
            self.note(si, a, Bad::Other("is a prefix that stands in no text"), why);
            return;
        }
        let prefix = st.str_val(a).to_ascii_uppercase();
        if prefix.is_empty() || !prefix.bytes().all(is_id) {
            return;
        }
        for (f, func) in ix.funcs.iter().enumerate() {
            if func.name.len() > prefix.len() && func.name.starts_with(&prefix) {
                self.extra.push(CallSite {
                    line: st.line,
                    caller: st.func,
                    callee: f as u32,
                    kind: CallKind::ByName,
                    via: "ObjEvent".to_string(),
                    at: (si as u32, a as u32),
                });
            }
        }
    }

    /// The functions called in the expression handed to `Execute`: every
    /// name of a function of the file that `(` follows, in the texts of
    /// the argument. What a variable adds to the expression is not read.
    fn executed(&mut self, si: usize, a: usize, b: usize, why: Why) {
        let ix = self.ix;
        let st = &ix.stmts[si];
        if !(a + 1 == b && st.toks[a].k == K::Str) {
            let joined = (a..b).any(|i| st.is_op(i, "&"));
            let what = if joined {
                "is put together with `&`: only its texts are read"
            } else {
                "stands in no text"
            };
            self.note(si, a, Bad::Other(what), why);
        }
        for i in a..b {
            if st.toks[i].k != K::Str {
                continue;
            }
            let val = st.str_val(i);
            let bytes = val.as_bytes();
            let mut k = 0;
            while k < bytes.len() {
                if !is_id(bytes[k]) {
                    k += 1;
                    continue;
                }
                let from = k;
                while k < bytes.len() && is_id(bytes[k]) {
                    k += 1;
                }
                let before = from.checked_sub(1).map(|p| bytes[p]);
                let mut after = k;
                while after < bytes.len() && bytes[after] == b' ' {
                    after += 1;
                }
                if matches!(before, Some(b'$' | b'.' | b'@')) || bytes.get(after) != Some(&b'(') {
                    continue;
                }
                if let Some(f) = ix.find_func(&val[from..k]) {
                    self.extra.push(CallSite {
                        line: st.line,
                        caller: st.func,
                        callee: f,
                        kind: CallKind::ByName,
                        via: "Execute".to_string(),
                        at: (si as u32, i as u32),
                    });
                }
            }
        }
    }

    /// The values a variable is given: (statement, tokens `[from, to)`,
    /// whether the value is an array of functions).
    fn given(&mut self, key: Key) -> Vec<(usize, usize, usize, bool)> {
        let ix = self.ix;
        let stmts: Vec<usize> = match key.scope {
            Some(f) => {
                let (a, b) = ix.body(f);
                (a..b).collect()
            }
            None => {
                let mut v: Vec<usize> = ix
                    .refs
                    .iter()
                    .filter(|r| r.var == key.var && r.write && ix.is_global_use(r))
                    .filter_map(|r| ix.stmt_at(r.line))
                    .collect();
                v.dedup();
                v
            }
        };
        let mut out = Vec::new();
        for si in stmts {
            let st = &ix.stmts[si];
            for (p, decl) in writes_of(st) {
                if ix.find_var(st.t(p)) != Some(key.var) || (p > 0 && st.is(p - 1, K::Ident, "FOR"))
                {
                    continue;
                }
                let whose = match decl {
                    Decl::Global => None,
                    Decl::Local => st.func,
                    _ => self.key(st, key.var, false).scope,
                };
                if whose != key.scope {
                    continue;
                }
                let j = skip_index(st, p + 1);
                let n = st.toks.len();
                if j >= n || st.toks[j].k != K::Op || !ASSIGN_OPS.contains(&st.t(j)) {
                    continue;
                }
                let indexed = j > p + 1;
                let declared = decl != Decl::None;
                // `$V = x` gives the variable; `$V[i] = x` an element;
                // `Local $V[2] = [x, y]` and `$V = $OTHER` the whole array.
                let array = match (key.elem, indexed, declared) {
                    (false, false, _) => false,
                    (false, true, _) => continue,
                    (true, true, false) => false,
                    (true, _, _) => true,
                };
                let end = if declared { item_end(st, j) } else { n };
                match st.t(j) {
                    "=" => out.push((si, j + 1, end, array)),
                    "&=" => {
                        let why = Why {
                            line: st.line,
                            how: How::Var(key),
                        };
                        self.note(si, j + 1, Bad::Joined, why);
                    }
                    _ => {}
                }
            }
        }
        out
    }

    /// From every variable that takes a function to what it is given: the
    /// arguments of the calls for a parameter and its default value, and
    /// the values assigned to it.
    fn spread(&mut self) {
        let ix = self.ix;
        while let Some(key) = self.queue.pop() {
            if let Some(f) = key.scope
                && let Some(p) = self.params(f).iter().position(|&v| v == key.var)
            {
                let fs = ix.funcs[f as usize].stmts.0 as usize;
                let st = &ix.stmts[fs];
                let why = Why {
                    line: st.line,
                    how: How::Param(key),
                };
                let name_at =
                    (0..st.toks.len()).find(|&i| st.toks[i].k == K::Ident && st.is_op(i + 1, "("));
                if let Some(at) = name_at
                    && let Some(&(a, b)) = arg_ranges(st, at).get(p)
                    && let Some(eq) = top_eq(st, a, b)
                {
                    self.mark(fs, eq + 1, b, why, key.elem);
                }
                let sites: Vec<(u32, u32)> = ix
                    .calls
                    .iter()
                    .filter(|c| c.callee == f && c.kind == CallKind::Call)
                    .map(|c| c.at)
                    .collect();
                for (si, at) in sites {
                    let st = &ix.stmts[si as usize];
                    if let Some(&(a, b)) = arg_ranges(st, at as usize).get(p) {
                        let why = Why {
                            line: st.line,
                            how: How::Param(key),
                        };
                        self.mark(si as usize, a, b, why, key.elem);
                    }
                }
            }
            for (si, a, b, array) in self.given(key) {
                let why = Why {
                    line: ix.stmts[si].line,
                    how: How::Var(key),
                };
                self.mark(si, a, b, why, array);
            }
        }
    }

    /// What a chain of reasons ends in.
    fn root(&self, mut why: Why) -> Root {
        for _ in 0..64 {
            match why.how {
                How::Builtin(_) => return Root::Builtin,
                How::Asked(_) => return Root::Asked,
                How::Called => return Root::Called,
                How::Param(k) | How::Var(k) => match self.taken.get(&k) {
                    Some(w) => why = *w,
                    None => return Root::Builtin,
                },
            }
        }
        Root::Builtin
    }

    /// `$V`, or `$V[..]` for an element of it.
    fn show(&self, key: Key) -> String {
        let name = &self.ix.var_names[key.var as usize];
        if key.elem {
            format!("${name}[..]")
        } else {
            format!("${name}")
        }
    }

    /// How it is known that a variable takes a function, as a sentence:
    /// "NMAIN hands $EP to Call (38261)".
    fn tell(&mut self, key: Key, depth: u32) -> String {
        let ix = self.ix;
        let Some(&why) = self.taken.get(&key) else {
            return String::new();
        };
        let var = self.show(key);
        let who = key.scope.map(|f| ix.funcs[f as usize].name.as_str());
        let l = why.line;
        let then = |next: String| {
            if next.is_empty() {
                next
            } else {
                format!(", and {next}")
            }
        };
        match why.how {
            How::Builtin(b) => match who {
                Some(f) => format!("{f} hands {var} to {b} ({l})"),
                None => format!("{var} is handed to {b} ({l})"),
            },
            How::Asked(b) => match who {
                Some(f) => format!("{f} asks {b} about {var} ({l})"),
                None => format!("{b} is asked about {var} ({l})"),
            },
            How::Called => match who {
                Some(f) => format!("{f} calls {var} ({l})"),
                None => format!("{var} is called ({l})"),
            },
            How::Param(k) => {
                let next = if depth < 3 {
                    then(self.tell(k, depth + 1))
                } else {
                    String::new()
                };
                let gname = k.scope.map_or("?", |g| ix.funcs[g as usize].name.as_str());
                match who {
                    Some(f) => format!("{f} hands {var} on to {gname} ({l}){next}"),
                    None => format!("{var} is handed on to {gname} ({l}){next}"),
                }
            }
            How::Var(k) => {
                let into = self.show(k);
                let next = if depth < 3 {
                    then(self.tell(k, depth + 1))
                } else {
                    String::new()
                };
                match who {
                    Some(f) => format!("{f} puts {var} into {into} ({l}){next}"),
                    None => format!("{var} is put into {into} ({l}){next}"),
                }
            }
        }
    }
}

/// Reads which parameters and variables take a function, and marks the
/// texts handed to them as calls by name.
pub fn classify(ix: &mut Index) {
    let mut work = Work {
        ix,
        params: HashMap::new(),
        taken: HashMap::new(),
        queue: Vec::new(),
        named: HashMap::new(),
        extra: Vec::new(),
        unread: Vec::new(),
    };
    work.seeds();
    work.spread();
    // Why each text names a function there.
    let named: Vec<((u32, u32), Why)> = work.named.iter().map(|(k, w)| (*k, *w)).collect();
    let mut taking: HashMap<(u32, u32), String> = HashMap::new();
    let mut via: HashMap<(u32, u32), String> = HashMap::new();
    for (at, why) in named {
        match why.how {
            How::Builtin(b) => {
                via.insert(at, b.to_string());
            }
            How::Param(k) => {
                taking.insert(at, work.tell(k, 0));
            }
            How::Var(k) => {
                via.insert(at, format!("${}", work.ix.var_names[k.var as usize]));
                taking.insert(at, work.tell(k, 0));
            }
            How::Asked(_) | How::Called => {}
        }
    }
    let mut takers: Vec<Taker> = Vec::new();
    let mut keys: Vec<Key> = work.taken.keys().copied().collect();
    keys.sort();
    for key in keys {
        let param = key
            .scope
            .and_then(|f| work.params(f).iter().position(|&v| v == key.var));
        takers.push(Taker {
            func: key.scope,
            var: work.show(key),
            param,
            why: work.tell(key, 0),
        });
    }
    takers.sort_by_key(|t| (t.func.unwrap_or(u32::MAX), t.param.is_none(), t.param));
    // The places where the name is not in the text.
    let mut unread: Vec<Unread> = Vec::new();
    for (si, _, bad, why) in std::mem::take(&mut work.unread) {
        // A variable that is only ever called holds a function or an
        // object: what a built-in or an object gives it is no function of
        // the file.
        if work.root(why) == Root::Called {
            let kept = match &bad {
                Bad::Call(name) => work.ix.find_func(name).is_some(),
                Bad::Nested(_) => true,
                _ => false,
            };
            if !kept {
                continue;
            }
        }
        let what = match &bad {
            Bad::Call(name) => format!("comes out of {name}(..)"),
            Bad::Object(var) => format!("comes out of the object {var}"),
            Bad::Joined => "is put together with `&`".to_string(),
            Bad::Nested(var) => {
                format!("is an array taken out of {var}[..]: what it holds is not followed")
            }
            Bad::Other(s) => s.to_string(),
        };
        let into = match why.how {
            How::Builtin("Execute") => "expression handed to Execute".to_string(),
            How::Builtin(b) => format!("value handed to {b}"),
            How::Param(k) => {
                let gname = k
                    .scope
                    .map_or("?", |g| work.ix.funcs[g as usize].name.as_str())
                    .to_string();
                let told = work.tell(k, 0);
                format!("value handed to {gname} ({told})")
            }
            How::Var(k) => {
                let told = work.tell(k, 0);
                format!("value given to {} ({told})", work.show(k))
            }
            How::Asked(_) | How::Called => continue,
        };
        unread.push(Unread {
            line: work.ix.stmts[si as usize].line,
            what: format!("the {into} {what}"),
        });
    }
    unread.sort_by_key(|u| u.line);
    let hits: HashMap<(u32, u32), ()> = work.named.keys().map(|k| (*k, ())).collect();
    let extra = std::mem::take(&mut work.extra);
    // A text: a call by name where a function is taken, a text elsewhere.
    let text_at: Vec<bool> = ix
        .calls
        .iter()
        .map(|c| {
            c.at.0 != u32::MAX
                && ix.stmts[c.at.0 as usize]
                    .toks
                    .get(c.at.1 as usize)
                    .is_some_and(|t| t.k == K::Str)
        })
        .collect();
    for (c, is_text) in ix.calls.iter_mut().zip(text_at) {
        if c.at.0 == u32::MAX {
            continue;
        }
        let hit = hits.contains_key(&c.at);
        match c.kind {
            CallKind::ByNameMaybe if hit => {
                c.kind = CallKind::ByName;
                if let Some(v) = via.get(&c.at) {
                    c.via = v.clone();
                }
            }
            CallKind::ByName if hit => {
                if let Some(v) = via.get(&c.at) {
                    c.via = v.clone();
                }
            }
            // In a built-in that takes a function, but not as the function.
            CallKind::ByName if taker(&c.via).is_some() => {
                c.kind = if is_text {
                    CallKind::ByNameMaybe
                } else {
                    CallKind::ByRef
                };
            }
            _ => {}
        }
    }
    if !extra.is_empty() {
        ix.calls.extend(extra);
        ix.calls.sort_by_key(|c| c.line);
    }
    ix.taking = taking;
    ix.takers = takers;
    ix.unread = unread;
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
Global $G_HANDLER = \"ONERROR\"
Global $NAMES[2] = [\"FIRST\", \"SECOND\"]
HotKeySet(\"^k\", KEYPROC)
HotKeySet(\"SAVE\")
START(\"MAINLOOP\")
Func START($EP, $TITLE = \"TITLE\")
Call(IsFunc($EP) ? FuncName($EP) : $EP)
DirRemove($TITLE & \"SPLIT\", 1)
EndFunc
Func THREAD($FN, $O = Null)
Return DllCallAddress(\"dword\", $P, \"str\", IsFunc($FN) ? FuncName($FN) : $FN, \"ptr\", $O)[0]
EndFunc
Func SORTED($LIST, $COMPARE = \"BYNAME\")
LOWER($LIST, $COMPARE)
EndFunc
Func LOWER($LIST, $CALLBACK)
Local $H = DllCallbackRegister($CALLBACK, \"int\", \"int;int\")
EndFunc
Func MAINLOOP()
THREAD(\"WORKER\", 0)
SORTED($NAMES)
SORTED($NAMES, \"BYSIZE\")
ObjEvent(\"AutoIt.Error\", $G_HANDLER)
ObjEvent($OBJ, \"Evt_\")
Execute(\"FIRST(\" & $X & \") + $SECOND(1)\")
AdlibRegister(\"TICK\", 250)
AdlibUnRegister(\"TOCK\")
Local $F = PICK
$F(1)
Call($NAMES[1])
DllCall(\"user32.dll\", \"int\", \"KeyProc\")
SHOW(\"TITLE\")
EndFunc
Func KEYPROC()
EndFunc
Func SAVE()
EndFunc
Func TITLE()
EndFunc
Func SPLIT()
EndFunc
Func WORKER()
EndFunc
Func BYNAME()
EndFunc
Func BYSIZE()
EndFunc
Func ONERROR()
EndFunc
Func EVT_DONE()
EndFunc
Func EVT_()
EndFunc
Func FIRST($A)
EndFunc
Func SECOND($A)
EndFunc
Func TICK()
EndFunc
Func TOCK()
EndFunc
Func PICK($A)
EndFunc
Func SHOW($TEXT)
MsgBox(0, \"\", $TEXT)
EndFunc
";

    /// How each function is named: (line, kind, via), in line order.
    fn uses(ix: &Index, name: &str) -> Vec<(u32, CallKind, String)> {
        let f = ix.find_func(name).unwrap();
        ix.calls
            .iter()
            .filter(|c| c.callee == f)
            .map(|c| (c.line, c.kind, c.via.clone()))
            .collect()
    }

    #[test]
    fn a_text_is_a_call_by_name_only_where_a_function_is_taken() {
        let ix = Index::parse(SAMPLE);
        let by = |l: u32, via: &str| (l, CallKind::ByName, via.to_string());
        let maybe = |l: u32, via: &str| (l, CallKind::ByNameMaybe, via.to_string());
        // The built-ins, each with the argument that is the function.
        assert_eq!(
            uses(&ix, "KEYPROC"),
            [by(3, "HotKeySet"), maybe(31, "DllCall")]
        );
        assert_eq!(uses(&ix, "SAVE"), [maybe(4, "HotKeySet")]);
        assert_eq!(uses(&ix, "TICK"), [by(26, "AdlibRegister")]);
        // Named, and not run.
        assert_eq!(uses(&ix, "TOCK"), [by(27, "AdlibUnRegister")]);
        assert!(!ix.calls.iter().find(|c| c.line == 27).unwrap().runs());
        // A parameter handed to Call, and one IsFunc is asked about.
        assert_eq!(uses(&ix, "MAINLOOP"), [by(5, "START")]);
        assert_eq!(uses(&ix, "WORKER"), [by(20, "THREAD")]);
        // Handed on to a parameter that goes to DllCallbackRegister, also
        // as the default value.
        assert_eq!(uses(&ix, "BYNAME"), [by(13, "SORTED")]);
        assert_eq!(uses(&ix, "BYSIZE"), [by(22, "SORTED")]);
        // A global that is handed to ObjEvent, and an array that is called
        // through.
        assert_eq!(uses(&ix, "ONERROR"), [by(1, "$G_HANDLER")]);
        assert_eq!(uses(&ix, "FIRST"), [by(2, "$NAMES"), by(25, "Execute")]);
        // `$SECOND(1)` in the text is a variable, no function.
        assert_eq!(uses(&ix, "SECOND"), [by(2, "$NAMES")]);
        // A prefix names every function that starts with it.
        assert_eq!(uses(&ix, "EVT_DONE"), [by(24, "ObjEvent")]);
        // The prefix itself is no name of a handler.
        assert_eq!(uses(&ix, "EVT_"), [maybe(24, "ObjEvent")]);
        // The bare name given to a variable that is called.
        assert_eq!(uses(&ix, "PICK"), [(28, CallKind::ByRef, String::new())]);
        // Texts that only equal a name.
        assert_eq!(uses(&ix, "TITLE"), [maybe(6, "START"), maybe(32, "SHOW")]);
        assert_eq!(uses(&ix, "SPLIT"), [maybe(8, "DirRemove")]);
        let why = |l: u32| {
            let c = ix
                .calls
                .iter()
                .find(|c| c.line == l && c.kind == CallKind::ByName)
                .unwrap();
            ix.taking.get(&c.at).cloned().unwrap_or_default()
        };
        assert_eq!(why(5), "START hands $EP to Call (7)");
        assert_eq!(why(20), "THREAD asks IsFunc about $FN (11)");
        assert_eq!(
            why(22),
            "SORTED hands $COMPARE on to LOWER (14), and LOWER hands $CALLBACK to \
             DllCallbackRegister (17)"
        );
        assert_eq!(why(1), "$G_HANDLER is handed to ObjEvent (23)");
        let takers: Vec<String> = ix
            .takers
            .iter()
            .filter(|t| t.param.is_some())
            .map(|t| t.why.clone())
            .collect();
        assert_eq!(
            takers,
            [
                "START hands $EP to Call (7)",
                "THREAD asks IsFunc about $FN (11)",
                "SORTED hands $COMPARE on to LOWER (14), and LOWER hands $CALLBACK to \
                 DllCallbackRegister (17)",
                "LOWER hands $CALLBACK to DllCallbackRegister (17)",
            ]
        );
        // The other variables that take a function: a local, two globals.
        let others: Vec<(Option<&str>, &str)> = ix
            .takers
            .iter()
            .filter(|t| t.param.is_none())
            .map(|t| {
                (
                    t.func.map(|f| ix.funcs[f as usize].name.as_str()),
                    t.var.as_str(),
                )
            })
            .collect();
        assert_eq!(
            others,
            [
                (Some("MAINLOOP"), "$F"),
                (None, "$G_HANDLER"),
                (None, "$NAMES[..]"),
            ]
        );
        // Where the name is not in the text.
        let unread: Vec<(u32, &str)> = ix
            .unread
            .iter()
            .map(|u| (u.line, u.what.as_str()))
            .collect();
        assert_eq!(
            unread,
            [(
                25,
                "the expression handed to Execute is put together with `&`: only its texts are \
                 read"
            )]
        );
    }

    #[test]
    fn a_name_that_is_not_in_the_text_is_said() {
        let ix = Index::parse(
            "Func SUB()\n\
             Local $S = DllStructCreate(\"char[64];\")\n\
             Local $FN = DllStructGetData($S, 1)\n\
             Call($FN, 1)\n\
             Call(\"ON\" & $S)\n\
             ObjEvent($O, $PREFIX)\n\
             Call($MAP.Item(\"x\"))\n\
             Call(\"ONE\")\n\
             EndFunc\n\
             Func ONE()\n\
             EndFunc\n",
        );
        let unread: Vec<(u32, &str)> = ix
            .unread
            .iter()
            .map(|u| (u.line, u.what.as_str()))
            .collect();
        assert_eq!(
            unread,
            [
                (
                    3,
                    "the value given to $FN (SUB hands $FN to Call (4)) comes out of \
                     DllStructGetData(..)"
                ),
                (5, "the value handed to Call is put together with `&`"),
                (
                    6,
                    "the value handed to ObjEvent is a prefix that stands in no text"
                ),
                (7, "the value handed to Call comes out of the object $MAP"),
            ]
        );
    }
}
