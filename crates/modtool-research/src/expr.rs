//! What an expression of the original gives as far as its text tells, and
//! which line gave a variable its value.
//!
//! Nothing here runs the program. A text is put together from the pieces
//! that stand in the source: string literals, constants, globals that get a
//! value in one line only, and local variables whose value at that place
//! comes from exactly one line. Everything else stays a hole that is shown
//! as it is written.

use std::cell::{OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::au3::{
    Decl, Index, K, Stmt, VarRef, arg_ranges, closing, item_end, signed_number, skip_index,
    text_of, writes_of,
};
use crate::cmd::{GlobalKind, tally};
use crate::flow::{ByRefDoes, Facts, block_effect};

// ---------------------------------------------------------------- arms

/// What kind of branch an arm is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ArmKind {
    /// The whole run of statements.
    Root,
    /// `If .. Then`, `ElseIf`, `Else`, and a `Case`: it runs or it does not.
    Branch,
    /// `For`, and a `While` with a condition: it may run no time at all.
    Loop,
    /// `Do`, `While 1`: it runs at least once.
    LoopOnce,
    /// `With`: it always runs.
    Plain,
}

#[derive(Clone, Copy, Debug)]
pub struct Arm {
    /// The arm around it; `u32::MAX` for the root.
    pub parent: u32,
    /// The statement that opened the block this arm is a branch of.
    pub open: usize,
    /// The statement this arm starts with: the opening line, or the
    /// `ElseIf`, `Else` or `Case` line.
    pub head: usize,
    pub kind: ArmKind,
    /// The statement after its last one: the next `ElseIf`, `Else` or
    /// `Case` line of its block, or the line that closes the block.
    pub end: usize,
    /// Nothing runs on after it: its last statement is a `Return` or an
    /// `Exit`, and no `ExitLoop`, `ContinueLoop` or `ContinueCase` in it
    /// can get past that line.
    pub dead_end: bool,
}

/// The blocks of one run of statements (a function body) as a tree of
/// arms: every statement stands in exactly one arm.
pub struct Arms {
    base: usize,
    of: Vec<u32>,
    arms: Vec<Arm>,
    /// For a line that opens or closes a loop: the arm of that loop. Its
    /// condition is looked at on every pass.
    own_loop: HashMap<usize, u32>,
}

/// Something that happens in a statement and that a later place may depend
/// on: a value given to a variable, a control made.
#[derive(Clone, Copy, Debug)]
pub struct Event {
    pub stmt: usize,
    /// It stands after the `Then` of a one-line `If`.
    pub inline: bool,
}

/// Which event a place depends on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reached {
    /// No event can have happened before it.
    Nothing,
    /// This event, on every way to the place.
    One(usize),
    /// It depends on the way taken.
    Several,
}

impl Arms {
    /// The arms of the statements `[from, to)`.
    pub fn new(ix: &Index, from: usize, to: usize) -> Arms {
        // The root is no branch of a block: it is opened by no statement.
        let mut arms = vec![Arm {
            parent: u32::MAX,
            open: usize::MAX,
            head: from,
            kind: ArmKind::Root,
            end: to,
            dead_end: false,
        }];
        let mut of = Vec::with_capacity(to.saturating_sub(from));
        let mut own_loop = HashMap::new();
        // The open blocks: (the arm around the block, its opening line).
        let mut stack: Vec<(u32, usize)> = Vec::new();
        let mut cur = 0u32;
        for (i, st) in ix.stmts.iter().enumerate().take(to).skip(from) {
            let (opens, branch, closes) = block_effect(st);
            if closes {
                if let Some((around, _)) = stack.pop() {
                    if matches!(arms[cur as usize].kind, ArmKind::Loop | ArmKind::LoopOnce) {
                        own_loop.insert(i, cur);
                    }
                    arms[cur as usize].end = i;
                    cur = around;
                }
                of.push(cur);
            } else if branch {
                if let Some(&(around, open)) = stack.last() {
                    arms[cur as usize].end = i;
                    arms.push(Arm {
                        parent: around,
                        open,
                        head: i,
                        kind: ArmKind::Branch,
                        end: to,
                        dead_end: false,
                    });
                    cur = arms.len() as u32 - 1;
                }
                of.push(cur);
            } else if opens {
                of.push(cur);
                let head = st.head();
                let kind = match head.as_str() {
                    "FOR" => ArmKind::Loop,
                    "DO" => ArmKind::LoopOnce,
                    "WHILE" => {
                        let always =
                            st.toks.len() == 2 && (st.t(1) == "1" || st.is(1, K::Ident, "TRUE"));
                        if always {
                            ArmKind::LoopOnce
                        } else {
                            ArmKind::Loop
                        }
                    }
                    "WITH" => ArmKind::Plain,
                    _ => ArmKind::Branch,
                };
                stack.push((cur, i));
                arms.push(Arm {
                    parent: cur,
                    open: i,
                    head: i,
                    kind,
                    end: to,
                    dead_end: false,
                });
                cur = arms.len() as u32 - 1;
                if matches!(kind, ArmKind::Loop | ArmKind::LoopOnce) {
                    own_loop.insert(i, cur);
                }
            } else {
                of.push(cur);
            }
        }
        // Which branches end the run: the last statement is a plain
        // `Return` or `Exit` of the branch itself.
        let dead = |a: usize, arm: &Arm| {
            if a == 0 || arm.kind != ArmKind::Branch || arm.end <= arm.head + 1 || arm.end > to {
                return false;
            }
            let last = arm.end - 1;
            let st = &ix.stmts[last];
            let ends = of[last - from] == a as u32
                && (st.is(0, K::Ident, "RETURN") || st.is(0, K::Ident, "EXIT"));
            let escapes = || {
                ix.stmts[arm.head..arm.end].iter().any(|s| {
                    (0..s.toks.len()).any(|i| {
                        s.toks[i].k == K::Ident
                            && ["EXITLOOP", "CONTINUELOOP", "CONTINUECASE"]
                                .iter()
                                .any(|w| s.t(i).eq_ignore_ascii_case(w))
                    })
                })
            };
            ends && !escapes()
        };
        let ends: Vec<bool> = arms
            .iter()
            .enumerate()
            .map(|(a, arm)| dead(a, arm))
            .collect();
        for (arm, end) in arms.iter_mut().zip(ends) {
            arm.dead_end = end;
        }
        Arms {
            base: from,
            of,
            arms,
            own_loop,
        }
    }

    /// Can nothing that happens in the statement `e` be followed by the
    /// statement `at`? True when `e` stands in a branch that ends the run
    /// and `at` stands outside that branch. A condition in an `ElseIf` or
    /// `Case` line is looked at before its branch is taken: the branch it
    /// starts does not count for it.
    fn cut_off(&self, e: usize, at: usize) -> bool {
        let mut a = self.of(e);
        let mine = self.of(at);
        let mut first = true;
        while a != 0 && a != u32::MAX {
            let arm = &self.arms[a as usize];
            let own_head = first && arm.head == e && arm.open != e;
            if arm.dead_end && !own_head && !self.within(mine, a) {
                return true;
            }
            first = false;
            a = arm.parent;
        }
        false
    }

    /// The arm a statement stands in.
    pub fn of(&self, stmt: usize) -> u32 {
        stmt.checked_sub(self.base)
            .and_then(|i| self.of.get(i))
            .copied()
            .unwrap_or(0)
    }

    pub fn arm(&self, a: u32) -> &Arm {
        &self.arms[a as usize]
    }

    /// Every arm, the root first.
    pub fn all(&self) -> &[Arm] {
        &self.arms
    }

    /// Is arm `inner` the arm `outer` or inside it?
    pub fn within(&self, mut inner: u32, outer: u32) -> bool {
        loop {
            if inner == outer {
                return true;
            }
            if inner == u32::MAX || inner == 0 {
                return false;
            }
            inner = self.arms[inner as usize].parent;
        }
    }

    /// The innermost arm around a statement that may not run: the line it
    /// starts with, and whether it is a loop. None: the statement runs
    /// whenever the function gets as far as it.
    pub fn under(&self, stmt: usize) -> Option<(usize, bool)> {
        let mut a = self.of(stmt);
        while a != 0 && a != u32::MAX {
            let arm = &self.arms[a as usize];
            match arm.kind {
                ArmKind::Branch => return Some((arm.head, false)),
                ArmKind::Loop => return Some((arm.head, true)),
                _ => {}
            }
            a = arm.parent;
        }
        None
    }

    /// The loops a statement stands in, the loop it opens or closes included.
    fn loops_around(&self, stmt: usize) -> Vec<u32> {
        let mut out: Vec<u32> = self.own_loop.get(&stmt).copied().into_iter().collect();
        let mut a = self.of(stmt);
        while a != 0 && a != u32::MAX {
            let arm = &self.arms[a as usize];
            if matches!(arm.kind, ArmKind::Loop | ArmKind::LoopOnce) && !out.contains(&a) {
                out.push(a);
            }
            a = arm.parent;
        }
        out
    }

    fn in_loop(&self, stmt: usize, lp: u32) -> bool {
        self.within(self.of(stmt), lp) || self.own_loop.get(&stmt) == Some(&lp)
    }

    /// Which of the events (in statement order) the statement `at` depends
    /// on. One event is named only when every way to `at` runs through it
    /// and no other event can come between: it stands above `at` in an arm
    /// around `at`, it is the last one above, and no other event stands in a
    /// loop that holds `at` but not the event.
    pub fn reaching(&self, events: &[Event], at: usize) -> Reached {
        // What happens in a branch that ends with `Return` is never
        // followed by a line outside that branch.
        let live = |e: &Event| !self.cut_off(e.stmt, at);
        let loops = self.loops_around(at);
        let comes_round = |but: Option<usize>| {
            events.iter().enumerate().any(|(k, e)| {
                Some(k) != but
                    && live(e)
                    && loops.iter().any(|&lp| {
                        self.in_loop(e.stmt, lp)
                            && but.is_none_or(|w| !self.in_loop(events[w].stmt, lp))
                    })
            })
        };
        let before = events.partition_point(|e| e.stmt < at);
        let Some(w) = (0..before).rev().find(|&k| live(&events[k])) else {
            return if comes_round(None) {
                Reached::Several
            } else {
                Reached::Nothing
            };
        };
        let e = &events[w];
        let on_every_way = !e.inline && self.within(self.of(at), self.of(e.stmt));
        if on_every_way && !comes_round(Some(w)) {
            Reached::One(w)
        } else {
            Reached::Several
        }
    }

    /// The first line above `at` that may leave the function before `at`
    /// is reached: a `Return` or `Exit` that does not stand in another
    /// branch of a block around `at`.
    pub fn leaves_before(&self, ix: &Index, at: usize) -> Option<usize> {
        let mine = self.of(at);
        let to = at.min(self.base + self.of.len());
        for (i, st) in ix.stmts.iter().enumerate().take(to).skip(self.base) {
            if !leaves(st) {
                continue;
            }
            // Walk up from the arm of the leaving line: in a sibling branch
            // of a block around `at` it cannot come first.
            let mut a = self.of(i);
            let mut other_branch = false;
            while a != 0 && a != u32::MAX {
                let arm = &self.arms[a as usize];
                if !self.within(mine, a)
                    && self.arms.iter().enumerate().any(|(k, s)| {
                        s.open == arm.open && k as u32 != a && self.within(mine, k as u32)
                    })
                {
                    other_branch = true;
                    break;
                }
                a = arm.parent;
            }
            if !other_branch {
                return Some(i);
            }
        }
        None
    }
}

/// Does the statement leave the function or the program: `Return`, `Exit`,
/// also after the `Then` of a one-line `If`?
pub fn leaves(st: &Stmt) -> bool {
    let at = then_at(st).map_or(0, |t| t + 1);
    st.is(at, K::Ident, "RETURN") || st.is(at, K::Ident, "EXIT")
}

/// The token of `Then` in a one-line `If cond Then statement`.
pub fn then_at(st: &Stmt) -> Option<usize> {
    if !st.is(0, K::Ident, "IF") {
        return None;
    }
    let n = st.toks.len();
    let mut depth = 0i32;
    for i in 1..n {
        match st.toks[i].k {
            K::Op => match st.t(i) {
                "(" | "[" => depth += 1,
                ")" | "]" => depth -= 1,
                _ => {}
            },
            K::Ident if depth == 0 && st.t(i).eq_ignore_ascii_case("Then") => {
                return (i + 1 < n).then_some(i);
            }
            _ => {}
        }
    }
    None
}

// -------------------------------------------------------------- pieces

/// One piece of a text put together from the source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Piece {
    /// A text that stands in the source. `through`: the function it is
    /// handed through before it is used, such as a translation.
    Text {
        text: String,
        through: Option<String>,
    },
    /// What the text of the program does not fix, as it is written.
    Hole(String),
}

/// An expression as pieces, with where the pieces came from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Value {
    pub pieces: Vec<Piece>,
    /// The variables that were replaced by the line that gives them their
    /// value: (name, line, how that line is the only one).
    pub from: Vec<(String, u32, &'static str)>,
}

impl Value {
    /// Does it hold any text of the source?
    pub fn has_text(&self) -> bool {
        self.pieces.iter().any(|p| matches!(p, Piece::Text { .. }))
    }

    /// Is every piece a text: nothing left open?
    pub fn is_whole(&self) -> bool {
        !self.pieces.is_empty() && self.pieces.iter().all(|p| matches!(p, Piece::Text { .. }))
    }

    /// As a path: texts as they are, holes in `<>`, the folder of the
    /// program as `<app>`.
    pub fn as_path(&self) -> String {
        let mut s = String::new();
        for p in &self.pieces {
            match p {
                Piece::Text { text, .. } => s.push_str(text),
                Piece::Hole(h) if h.eq_ignore_ascii_case("@ScriptDir") => s.push_str("<app>"),
                Piece::Hole(h) => {
                    s.push('<');
                    s.push_str(h);
                    s.push('>');
                }
            }
        }
        s
    }

    /// As a text shown to the user: texts in quotes, holes as written,
    /// joined by `&`; a text handed through a function names it after it.
    pub fn as_text(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        for p in &self.pieces {
            match p {
                Piece::Text { text, through } => match through {
                    Some(f) => parts.push(format!("\"{text}\" ({f})")),
                    None => parts.push(format!("\"{text}\"")),
                },
                Piece::Hole(h) => parts.push(h.clone()),
            }
        }
        if parts.is_empty() {
            "\"\"".to_string()
        } else {
            parts.join(" & ")
        }
    }

    /// The texts of the source in it, each with the function it is handed
    /// through.
    #[cfg(test)]
    pub fn texts(&self) -> impl Iterator<Item = (&str, Option<&str>)> {
        self.pieces.iter().filter_map(|p| match p {
            Piece::Text { text, through } => Some((text.as_str(), through.as_deref())),
            Piece::Hole(_) => None,
        })
    }

    /// The holes: what stays open.
    pub fn holes(&self) -> impl Iterator<Item = &str> {
        self.pieces.iter().filter_map(|p| match p {
            Piece::Hole(h) => Some(h.as_str()),
            Piece::Text { .. } => None,
        })
    }

    /// The same value with every hole put through `f`: a hole for which it
    /// gives a value is replaced by the pieces of that value.
    pub fn subst(&self, f: &dyn Fn(&str) -> Option<Value>) -> Value {
        let mut out = Value {
            pieces: Vec::new(),
            from: self.from.clone(),
        };
        for p in &self.pieces {
            match p {
                Piece::Hole(h) => match f(h) {
                    Some(v) => out.append(v),
                    None => out.push(p.clone()),
                },
                Piece::Text { .. } => out.push(p.clone()),
            }
        }
        out
    }

    /// One hole and nothing else that can be read: texts of signs and
    /// blanks only beside it. The hole is given back.
    pub fn only_hole(&self) -> Option<&str> {
        let mut hole = None;
        for p in &self.pieces {
            match p {
                Piece::Hole(h) if hole.is_none() => hole = Some(h.as_str()),
                Piece::Hole(_) => return None,
                Piece::Text { text, .. } if text.chars().any(char::is_alphanumeric) => {
                    return None;
                }
                Piece::Text { .. } => {}
            }
        }
        hole
    }

    fn push(&mut self, p: Piece) {
        // Two texts side by side are one text.
        if let (
            Some(Piece::Text {
                text: last,
                through: t1,
            }),
            Piece::Text { text, through: t2 },
        ) = (self.pieces.last_mut(), &p)
            && t1 == t2
        {
            last.push_str(text);
            return;
        }
        self.pieces.push(p);
    }

    fn append(&mut self, other: Value) {
        for p in other.pieces {
            self.push(p);
        }
        for f in other.from {
            if !self.from.contains(&f) {
                self.from.push(f);
            }
        }
    }
}

// --------------------------------------------------------------- world

/// What one line gives a variable of a function.
#[derive(Clone, Copy, Debug)]
pub struct LocalWrite {
    pub stmt: usize,
    pub inline: bool,
    /// The expression of a plain `$X = expression`: its tokens `[from, to)`.
    /// None: an element, `&=`, a loop variable, a change through `ByRef`.
    pub expr: Option<(usize, usize)>,
    /// The expression of `$X &= expression`: what is put behind what the
    /// variable held.
    pub append: Option<(usize, usize)>,
}

/// The variable a hole names: `$P` for `$P` and for `$P [changed at 12]`.
pub fn hole_var(hole: &str) -> &str {
    match hole.find(" [changed at ") {
        Some(at) => &hole[..at],
        None => hole,
    }
}

/// One function (or the top level) as a place to look variables up in.
pub struct Scope {
    pub func: Option<u32>,
    /// Its statements `[a, b)`, without the `Func` and `EndFunc` lines.
    pub a: usize,
    pub b: usize,
    pub arms: Arms,
    writes: OnceCell<HashMap<u32, Rc<Vec<LocalWrite>>>>,
    /// `If $P = Default Then $P = value` for a parameter: the statement
    /// and the tokens of the value. Such a line is no change of what the
    /// caller handed in.
    fills: RefCell<HashMap<u32, (usize, usize, usize)>>,
}

/// How the line that declares a global is the only one that gives it a
/// value.
pub const DECLARED: &str = "declared there, no line writes it again";

/// What a global holds, when one line says so.
#[derive(Clone, Debug)]
pub enum GlobalValue {
    /// The only line that gives it a value: statement and tokens `[from,
    /// to)` of the expression; and how that line is the only one.
    Is {
        stmt: usize,
        from: usize,
        to: usize,
        how: &'static str,
    },
    /// An Enum member.
    Number(String),
    /// No line gives it a value: it holds "".
    Never,
    /// Several lines give it a value, or one that cannot be followed.
    Open,
}

/// The whole original as a place to look values up in.
pub struct World<'a> {
    pub ix: &'a Index,
    pub fx: &'a Facts,
    by_var: OnceCell<Vec<Vec<u32>>>,
    globals: RefCell<HashMap<u32, Rc<GlobalValue>>>,
    scopes: RefCell<HashMap<Option<u32>, Rc<Scope>>>,
    /// Functions of one parameter that give it back, or what a table holds
    /// under it: a translation. A text handed to one is read through it.
    pub pass: HashSet<u32>,
}

/// How deep one value may lead to the next.
const MAX_DEPTH: u32 = 8;

struct Walk {
    depth: u32,
    unwrap: bool,
    /// The variables that are being read, each with the line that gives
    /// it its value (`usize::MAX` for a global).
    seen: Vec<(u32, usize)>,
}

impl<'a> World<'a> {
    pub fn new(ix: &'a Index, fx: &'a Facts) -> World<'a> {
        let mut w = World {
            ix,
            fx,
            by_var: OnceCell::new(),
            globals: RefCell::new(HashMap::new()),
            scopes: RefCell::new(HashMap::new()),
            pass: HashSet::new(),
        };
        w.pass = w.find_pass();
        w
    }

    /// The uses of each global, as numbers of `ix.refs`.
    fn by_var(&self) -> &Vec<Vec<u32>> {
        self.by_var.get_or_init(|| {
            let mut by: Vec<Vec<u32>> = vec![Vec::new(); self.ix.var_names.len()];
            for (i, r) in self.ix.refs.iter().enumerate() {
                if self.ix.globals.contains(&r.var) {
                    by[r.var as usize].push(i as u32);
                }
            }
            by
        })
    }

    /// All the places that name a global, in file order.
    pub fn refs_of(&self, var: u32) -> Vec<&'a VarRef> {
        self.by_var()[var as usize]
            .iter()
            .map(|&i| &self.ix.refs[i as usize])
            .collect()
    }

    /// The functions that give back their one parameter unchanged on one
    /// way and what a table holds under it on another (`Return $P` with no
    /// line above that changes `$P`, and a `Return` with `.Item($P)`), and
    /// the functions that only hand their parameter to one of those.
    fn find_pass(&self) -> HashSet<u32> {
        let ix = self.ix;
        let mut out = HashSet::new();
        for (f, ps) in self.fx.params.iter().enumerate() {
            if ps.len() != 1 || ps[0].byref {
                continue;
            }
            let name = &ps[0].name;
            let (a, b) = ix.body(f as u32);
            let is_p = |st: &Stmt, i: usize| {
                i < st.toks.len()
                    && st.toks[i].k == K::Var
                    && st.t(i)[1..].eq_ignore_ascii_case(name)
            };
            let mut written = false;
            let (mut plain, mut looked_up) = (false, false);
            for st in &ix.stmts[a..b] {
                let r = crate::au3::return_at(st);
                if let Some(r) = r {
                    let n = st.toks.len();
                    if !written && r + 2 == n && is_p(st, r + 1) {
                        plain = true;
                    }
                    looked_up |= (r + 1..n.saturating_sub(4)).any(|i| {
                        st.is_op(i, ".")
                            && st.is(i + 1, K::Ident, "ITEM")
                            && st.is_op(i + 2, "(")
                            && is_p(st, i + 3)
                            && st.is_op(i + 4, ")")
                    });
                }
                if writes_of(st).iter().any(|&(p, _)| is_p(st, p)) {
                    written = true;
                }
            }
            if plain && looked_up {
                out.insert(f as u32);
            }
        }
        // `Func GT($TEXT)` / `Return GUI_TRANSLATE($TEXT)`.
        loop {
            let mut more = Vec::new();
            for (f, ps) in self.fx.params.iter().enumerate() {
                if ps.len() != 1 || out.contains(&(f as u32)) {
                    continue;
                }
                let (a, b) = ix.body(f as u32);
                if b != a + 1 {
                    continue;
                }
                let st = &ix.stmts[a];
                let hands_on = st.toks.len() == 5
                    && st.is(0, K::Ident, "RETURN")
                    && st.toks[1].k == K::Ident
                    && st.is_op(2, "(")
                    && st.toks[3].k == K::Var
                    && st.t(3)[1..].eq_ignore_ascii_case(&ps[0].name)
                    && st.is_op(4, ")")
                    && ix.find_func(st.t(1)).is_some_and(|g| out.contains(&g));
                if hands_on {
                    more.push(f as u32);
                }
            }
            if more.is_empty() {
                break;
            }
            out.extend(more);
        }
        out
    }

    /// The scope of a function; of the top level for None.
    pub fn scope(&self, func: Option<u32>) -> Rc<Scope> {
        if let Some(s) = self.scopes.borrow().get(&func) {
            return s.clone();
        }
        let (a, b) = match func {
            Some(f) => self.ix.body(f),
            None => (0, 0),
        };
        let s = Rc::new(Scope {
            func,
            a,
            b,
            arms: Arms::new(self.ix, a, b),
            writes: OnceCell::new(),
            fills: RefCell::new(HashMap::new()),
        });
        self.scopes.borrow_mut().insert(func, s.clone());
        s
    }

    /// Does the name mean a variable of the function itself at this line?
    pub fn is_local(&self, sc: &Scope, var: u32, line: u32) -> bool {
        sc.func.is_some()
            && (!self.ix.globals.contains(&var) || self.ix.is_local_at(sc.func, var, line))
    }

    /// The lines of a function that give one of its own variables a value,
    /// in statement order: assignments, declarations, loop variables, and
    /// calls that change it through a `ByRef` parameter.
    pub fn local_writes(&self, sc: &Scope, var: u32) -> Rc<Vec<LocalWrite>> {
        let all = sc.writes.get_or_init(|| {
            let ix = self.ix;
            let mut by: HashMap<u32, Vec<LocalWrite>> = HashMap::new();
            let params: &[crate::au3::Param] = match sc.func {
                Some(f) => &self.fx.params[f as usize],
                None => &[],
            };
            for si in sc.a..sc.b {
                let st = &ix.stmts[si];
                let ws = writes_of(st);
                let inline = !ws.is_empty() && st.is(0, K::Ident, "IF");
                // `If $P = Default Then $P = value`: the parameter keeps what
                // the caller handed in, unless that was the word `Default`.
                if let [(5, Decl::None)] = ws[..]
                    && st.toks.len() > 7
                    && st.is(0, K::Ident, "IF")
                    && st.toks[1].k == K::Var
                    && st.is_op(2, "=")
                    && st.t(3).eq_ignore_ascii_case("Default")
                    && st.is(4, K::Ident, "THEN")
                    && st.t(5).eq_ignore_ascii_case(st.t(1))
                    && st.is_op(6, "=")
                    && params
                        .iter()
                        .any(|q| q.name.eq_ignore_ascii_case(&st.t(1)[1..]))
                    && let Some(v) = ix.find_var(st.t(1))
                {
                    sc.fills
                        .borrow_mut()
                        .entry(v)
                        .or_insert((si, 7, st.toks.len()));
                    continue;
                }
                for &(p, decl) in &ws {
                    let Some(v) = ix.find_var(st.t(p)) else {
                        continue;
                    };
                    let is_for = p > 0 && st.is(p - 1, K::Ident, "FOR");
                    let j = skip_index(st, p + 1);
                    let end = if decl == Decl::None {
                        st.toks.len()
                    } else {
                        item_end(st, j)
                    };
                    let whole = !is_for && j == p + 1 && j + 1 < end;
                    let expr = (whole && st.is_op(j, "=")).then_some((j + 1, end));
                    let append = (whole && st.is_op(j, "&=")).then_some((j + 1, end));
                    by.entry(v).or_default().push(LocalWrite {
                        stmt: si,
                        inline,
                        expr,
                        append,
                    });
                }
            }
            // A call that hands the variable to a `ByRef` parameter the
            // called function writes changes it too.
            let calls = &self.fx.calls;
            let from = calls.partition_point(|c| (c.stmt as usize) < sc.a);
            for c in calls[from..]
                .iter()
                .take_while(|c| (c.stmt as usize) < sc.b)
            {
                for (j, &v) in c.vars.iter().enumerate() {
                    if v != u32::MAX && self.fx.writes_param(c.callee, j).is_some() {
                        by.entry(v).or_default().push(LocalWrite {
                            stmt: c.stmt as usize,
                            inline: then_at(&ix.stmts[c.stmt as usize]).is_some(),
                            expr: None,
                            append: None,
                        });
                    }
                }
            }
            by.into_iter()
                .map(|(v, mut ws)| {
                    ws.sort_by_key(|w| w.stmt);
                    (v, Rc::new(ws))
                })
                .collect()
        });
        all.get(&var).cloned().unwrap_or_default()
    }

    /// The value a function gives one of its parameters when the caller
    /// hands in the word `Default`: the statement and the tokens of the
    /// value in `If $P = Default Then $P = value`.
    pub fn default_fill(&self, sc: &Scope, var: u32) -> Option<(usize, usize, usize)> {
        self.local_writes(sc, var);
        sc.fills.borrow().get(&var).copied()
    }

    /// The line that gives a variable of the function its value at the
    /// statement `at`, when every way to `at` runs through that line.
    pub fn local_value(&self, sc: &Scope, var: u32, at: usize) -> (Reached, Rc<Vec<LocalWrite>>) {
        let ws = self.local_writes(sc, var);
        let events: Vec<Event> = ws
            .iter()
            .map(|w| Event {
                stmt: w.stmt,
                inline: w.inline,
            })
            .collect();
        (sc.arms.reaching(&events, at), ws)
    }

    /// What a global holds, when exactly one line gives it a value and that
    /// line names no variable of a function.
    pub fn global_value(&self, var: u32) -> Rc<GlobalValue> {
        if let Some(g) = self.globals.borrow().get(&var) {
            return g.clone();
        }
        let g = Rc::new(self.find_global_value(var));
        self.globals.borrow_mut().insert(var, g.clone());
        g
    }

    fn find_global_value(&self, var: u32) -> GlobalValue {
        let ix = self.ix;
        let refs = self.refs_of(var);
        let t = tally(ix, self.fx, var, &refs);
        if t.kind == GlobalKind::Enum {
            return t.value.map_or(GlobalValue::Open, GlobalValue::Number);
        }
        if t.handed.iter().any(|h| h.does == ByRefDoes::Writes) {
            return GlobalValue::Open;
        }
        // The lines that give it a value: declarations with `=` and writers.
        let mut found: Option<(usize, usize, usize, &'static str)> = None;
        let mut lines = 0;
        let declared = t.decls.iter().map(|&l| (l, true));
        // A `Global` line in a function is a declaration and a writer: it
        // is looked at once, as the declaration.
        let written = t
            .writers
            .iter()
            .flat_map(|w| w.1.iter().map(|&l| (l, false)))
            .filter(|(l, _)| !t.decls.contains(l));
        for (line, is_decl) in declared.chain(written) {
            let Some(si) = ix.stmt_at(line) else {
                return GlobalValue::Open;
            };
            let st = &ix.stmts[si];
            for (p, decl) in writes_of(st) {
                if ix.find_var(st.t(p)) != Some(var) {
                    continue;
                }
                let j = skip_index(st, p + 1);
                let valued = j < st.toks.len()
                    && st.toks[j].k == K::Op
                    && crate::au3::ASSIGN_OPS.contains(&st.t(j));
                if !valued {
                    if !is_decl || j != p + 1 {
                        // An array with a size and no values: open.
                        lines += 2;
                    }
                    continue;
                }
                lines += 1;
                if j != p + 1 || st.t(j) != "=" || p > 0 && st.is(p - 1, K::Ident, "FOR") {
                    return GlobalValue::Open;
                }
                let end = if decl == Decl::None {
                    st.toks.len()
                } else {
                    item_end(st, j)
                };
                let how = if is_decl {
                    DECLARED
                } else {
                    "its only assignment"
                };
                found = Some((si, j + 1, end, how));
            }
        }
        match (lines, found) {
            (0, _) => GlobalValue::Never,
            (1, Some((si, from, to, how))) => {
                // A value made from a variable of the function it stands in
                // says nothing outside that function.
                let st = &ix.stmts[si];
                let names_local = st.func.is_some()
                    && (from..to).any(|i| {
                        st.toks[i].k == K::Var
                            && ix.find_var(st.t(i)).is_none_or(|v| {
                                !ix.globals.contains(&v) || ix.is_local_at(st.func, v, st.line)
                            })
                    });
                if names_local || from >= to {
                    GlobalValue::Open
                } else {
                    GlobalValue::Is {
                        stmt: si,
                        from,
                        to,
                        how,
                    }
                }
            }
            _ => GlobalValue::Open,
        }
    }

    /// The expression in the tokens `[a, b)` of a statement as pieces.
    /// `unwrap`: read a text through the translation it is handed to.
    pub fn value(&self, sc: &Scope, stmt: usize, a: usize, b: usize, unwrap: bool) -> Value {
        let mut walk = Walk {
            depth: 0,
            unwrap,
            seen: Vec::new(),
        };
        self.concat(sc, stmt, a, b, &mut walk)
    }

    fn concat(&self, sc: &Scope, si: usize, a: usize, b: usize, walk: &mut Walk) -> Value {
        let st = &self.ix.stmts[si];
        let (a, b) = strip_brackets(st, a, b);
        let mut out = Value::default();
        if a >= b {
            return out;
        }
        // A comparison or a logical word outside brackets: no text at all.
        let mut depth = 0i32;
        let mut cuts = Vec::new();
        for i in a..b {
            match st.toks[i].k {
                K::Op => match st.t(i) {
                    "(" | "[" => depth += 1,
                    ")" | "]" => depth -= 1,
                    "&" if depth == 0 => cuts.push(i),
                    "=" | "==" | "<>" | "<" | ">" | "<=" | ">=" | "?" | ":" if depth == 0 => {
                        out.push(Piece::Hole(text_of(st, a, b).to_string()));
                        return out;
                    }
                    _ => {}
                },
                K::Ident if depth == 0 => {
                    let w = st.t(i);
                    if ["AND", "OR", "NOT"]
                        .iter()
                        .any(|k| w.eq_ignore_ascii_case(k))
                    {
                        out.push(Piece::Hole(text_of(st, a, b).to_string()));
                        return out;
                    }
                }
                _ => {}
            }
        }
        let mut from = a;
        for cut in cuts.into_iter().chain([b]) {
            let part = self.part(sc, si, from, cut, walk);
            out.append(part);
            from = cut + 1;
        }
        out
    }

    fn part(&self, sc: &Scope, si: usize, a: usize, b: usize, walk: &mut Walk) -> Value {
        let ix = self.ix;
        let st = &ix.stmts[si];
        let mut out = Value::default();
        let (a2, b2) = strip_brackets(st, a, b);
        if (a2, b2) != (a, b) {
            return self.concat(sc, si, a2, b2, walk);
        }
        if a >= b {
            return out;
        }
        let hole = |out: &mut Value| out.push(Piece::Hole(text_of(st, a, b).to_string()));
        if let Some(v) = signed_number(st, a, b) {
            out.push(Piece::Text {
                text: crate::au3::show_number(v),
                through: None,
            });
            return out;
        }
        if a + 1 == b {
            match st.toks[a].k {
                K::Str => out.push(Piece::Text {
                    text: st.str_val(a),
                    through: None,
                }),
                K::Var => match self.var(sc, si, a, walk) {
                    Some(v) => out.append(v),
                    // A parameter that lines above have changed is not what
                    // the caller handed in any more.
                    None => match self.changed_param(sc, si, a, walk) {
                        Some(lines) => {
                            out.push(Piece::Hole(format!("{} [changed at {lines}]", st.t(a))));
                        }
                        None => hole(&mut out),
                    },
                },
                _ => hole(&mut out),
            }
            return out;
        }
        // `GT("text")`: the text, read through the function.
        if walk.unwrap
            && st.toks[a].k == K::Ident
            && st.is_op(a + 1, "(")
            && closing(st, a + 1) == Some(b - 1)
            && let Some(f) = ix.find_func(st.t(a))
            && self.pass.contains(&f)
            && let [(x, y)] = arg_ranges(st, a)[..]
        {
            let mut inner = self.concat(sc, si, x, y, walk);
            let name = ix.funcs[f as usize].name.clone();
            for p in &mut inner.pieces {
                if let Piece::Text { through, .. } = p
                    && through.is_none()
                {
                    *through = Some(name.clone());
                }
            }
            return inner;
        }
        // `String($X)`, `Int($X)`, `Number($X)`: the same thing, as a text or
        // as a number.
        if st.toks[a].k == K::Ident
            && st.is_op(a + 1, "(")
            && closing(st, a + 1) == Some(b - 1)
            && ["STRING", "INT", "NUMBER"]
                .iter()
                .any(|w| st.t(a).eq_ignore_ascii_case(w))
            && ix.find_func(st.t(a)).is_none()
            && let [(x, y)] = arg_ranges(st, a)[..]
        {
            return self.concat(sc, si, x, y, walk);
        }
        // `StringRegExpReplace($PATH, "[\\/]+$", "")` takes the slashes off
        // the end of a path and nothing else: the path is the same one.
        if st.is(a, K::Ident, "STRINGREGEXPREPLACE")
            && st.is_op(a + 1, "(")
            && closing(st, a + 1) == Some(b - 1)
            && let [(x, y), (p1, p2), (r1, r2)] = arg_ranges(st, a)[..]
            && p1 + 1 == p2
            && r1 + 1 == r2
            && st.toks[p1].k == K::Str
            && st.toks[r1].k == K::Str
            && st.str_val(p1) == r"[\\/]+$"
            && st.str_val(r1).is_empty()
        {
            let mut v = self.concat(sc, si, x, y, walk);
            // Where the end is a text of the source they are taken off here.
            if let Some(Piece::Text { text, .. }) = v.pieces.last_mut() {
                let kept = text.trim_end_matches(['\\', '/']).len();
                text.truncate(kept);
                if text.is_empty() {
                    v.pieces.pop();
                }
            }
            return v;
        }
        hole(&mut out);
        out
    }

    /// The lines above `si` that change the parameter at token `i`, when
    /// it is a parameter of the function and no single line fixes it.
    fn changed_param(&self, sc: &Scope, si: usize, i: usize, walk: &mut Walk) -> Option<String> {
        let ix = self.ix;
        let st = &ix.stmts[si];
        let f = sc.func?;
        let name = &st.t(i)[1..];
        if !self.fx.params[f as usize]
            .iter()
            .any(|p| p.name.eq_ignore_ascii_case(name))
        {
            return None;
        }
        let var = ix.find_var(st.t(i))?;
        let (reached, ws) = self.local_value(sc, var, si);
        if reached == Reached::Nothing {
            return None;
        }
        // `$ID = String(Int($ID))`: the same thing in another dress.
        if let Reached::One(k) = reached
            && let Some((x, y)) = ws[k].expr
            && walk.depth < MAX_DEPTH
            && !walk.seen.contains(&(var, ws[k].stmt))
        {
            walk.depth += 1;
            walk.seen.push((var, ws[k].stmt));
            let v = self.concat(sc, ws[k].stmt, x, y, walk);
            walk.seen.pop();
            walk.depth -= 1;
            if let [Piece::Hole(h)] = &v.pieces[..]
                && h.eq_ignore_ascii_case(st.t(i))
            {
                return None;
            }
        }
        let mut lines: Vec<String> = ws
            .iter()
            .filter(|w| w.stmt < si)
            .take(3)
            .map(|w| ix.stmts[w.stmt].line.to_string())
            .collect();
        if lines.is_empty() {
            // Only a line further down in a loop reaches it.
            lines = ws
                .iter()
                .take(3)
                .map(|w| ix.stmts[w.stmt].line.to_string())
                .collect();
        }
        if ws.len() > lines.len() {
            lines.push("..".to_string());
        }
        Some(lines.join(", "))
    }

    /// The value of the variable at token `i`, when one line gives it.
    fn var(&self, sc: &Scope, si: usize, i: usize, walk: &mut Walk) -> Option<Value> {
        let var = self.ix.find_var(self.ix.stmts[si].t(i))?;
        self.var_at(sc, si, var, walk)
    }

    /// The value a variable has at the statement `si`.
    fn var_at(&self, sc: &Scope, si: usize, var: u32, walk: &mut Walk) -> Option<Value> {
        let ix = self.ix;
        let st = &ix.stmts[si];
        if walk.depth >= MAX_DEPTH {
            return None;
        }
        let name = format!("${}", ix.var_names[var as usize]);
        let (at, from, to, how, inner_scope);
        let mut before: Option<Value> = None;
        if self.is_local(sc, var, st.line) {
            let (reached, ws) = self.local_value(sc, var, si);
            let Reached::One(k) = reached else {
                return None;
            };
            if walk.seen.contains(&(var, ws[k].stmt)) {
                return None;
            }
            if let Some((x, y)) = ws[k].append {
                // `$X &= more`: what it held before, and more behind it.
                walk.depth += 1;
                walk.seen.push((var, ws[k].stmt));
                let held = self.var_at(sc, ws[k].stmt, var, walk);
                walk.seen.pop();
                walk.depth -= 1;
                before = Some(match held {
                    Some(v) => v,
                    // A parameter no line above changes: the name says it.
                    None if self.local_value(sc, var, ws[k].stmt).0 == Reached::Nothing
                        && sc.func.is_some_and(|f| {
                            self.fx.params[f as usize]
                                .iter()
                                .any(|p| p.name.eq_ignore_ascii_case(&name[1..]))
                        }) =>
                    {
                        Value {
                            pieces: vec![Piece::Hole(name.clone())],
                            from: Vec::new(),
                        }
                    }
                    None => return None,
                });
                (at, from, to, how) = (ws[k].stmt, x, y, "the line that adds to it there");
            } else {
                let (x, y) = ws[k].expr?;
                (at, from, to, how) = (ws[k].stmt, x, y, "the line that gives it its value there");
            }
            inner_scope = None;
        } else {
            if walk.seen.contains(&(var, usize::MAX)) {
                return None;
            }
            match &*self.global_value(var) {
                GlobalValue::Is {
                    stmt,
                    from: x,
                    to: y,
                    how: h,
                } => {
                    (at, from, to, how) = (*stmt, *x, *y, *h);
                    // The line stands somewhere else: at the top level, or
                    // in a function of which it names no variable.
                    inner_scope = Some(self.scope(None));
                }
                GlobalValue::Number(n) => {
                    return Some(Value {
                        pieces: vec![Piece::Text {
                            text: n.clone(),
                            through: None,
                        }],
                        from: Vec::new(),
                    });
                }
                _ => return None,
            }
        }
        walk.depth += 1;
        walk.seen.push((
            var,
            if inner_scope.is_some() {
                usize::MAX
            } else {
                at
            },
        ));
        let more = match &inner_scope {
            Some(top) => self.concat(top, at, from, to, walk),
            None => self.concat(sc, at, from, to, walk),
        };
        walk.seen.pop();
        walk.depth -= 1;
        let mut v = match before {
            Some(mut b) => {
                b.append(more);
                b
            }
            None => more,
        };
        // A value that is one open thing says no more than the name does.
        if !v.has_text() {
            return None;
        }
        let note = (name, ix.stmts[at].line, how);
        if !v.from.contains(&note) {
            v.from.push(note);
        }
        Some(v)
    }

    /// The number an expression gives when it is made of numbers and of
    /// constants: `2`, `$FO_OVERWRITE + $FO_CREATEPATH`, `BitOR(1, 8)`.
    pub fn number(&self, sc: &Scope, si: usize, a: usize, b: usize) -> Option<i64> {
        let st = &self.ix.stmts[si];
        let (a, b) = strip_brackets(st, a, b);
        if a >= b {
            return None;
        }
        if let Some(v) = signed_number(st, a, b) {
            return (v.fract() == 0.0).then_some(v as i64);
        }
        // `BitOR(x, y, ..)`
        if st.is(a, K::Ident, "BITOR") && closing(st, a + 1) == Some(b - 1) {
            let mut all = 0i64;
            for (x, y) in arg_ranges(st, a) {
                all |= self.number(sc, si, x, y)?;
            }
            return Some(all);
        }
        // A sum outside brackets.
        let mut depth = 0i32;
        for i in (a + 1..b).rev() {
            if st.toks[i].k != K::Op {
                continue;
            }
            match st.t(i) {
                ")" | "]" => depth += 1,
                "(" | "[" => depth -= 1,
                "+" if depth == 0
                    && i + 1 < b
                    && !st.is_op(i - 1, "+")
                    && !st.is_op(i - 1, "-") =>
                {
                    return Some(self.number(sc, si, a, i)? + self.number(sc, si, i + 1, b)?);
                }
                _ => {}
            }
        }
        if a + 1 == b && st.toks[a].k == K::Var {
            let v = self.value(sc, si, a, b, false);
            if let [Piece::Text { text, .. }] = &v.pieces[..] {
                return crate::au3::number(text)
                    .filter(|n| n.fract() == 0.0)
                    .map(|n| n as i64);
            }
        }
        None
    }
}

/// The tokens inside the brackets when `[a, b)` is one bracketed whole.
pub fn strip_brackets(st: &Stmt, mut a: usize, mut b: usize) -> (usize, usize) {
    while b > a + 1 && st.is_op(a, "(") && closing(st, a) == Some(b - 1) {
        a += 1;
        b -= 1;
    }
    (a, b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::ctx;

    const SAMPLE: &str = r#"Global $APPRES = @ScriptDir & "\res\"
Global $ICON = $APPRES & "icon.bmp"
Global $TARGET
Global $MANY = 1
Global $ODICT = 0
Global Const $FO_OVERWRITE = 2
Global Const $FO_CREATEPATH = 8
Enum $E_A, $E_B, $E_C
Func SETUP($ID)
$TARGET = @ScriptDir & "\new_mods"
$MANY = 2
EndFunc
Func TR($TEXT)
If $ODICT = 0 Then Return $TEXT
If $ODICT.Exists($TEXT) Then Return $ODICT.Item($TEXT)
Return $TEXT
EndFunc
Func T($TEXT)
Return TR($TEXT)
EndFunc
Func LOOKUP($ID)
$ID = StringStripWS($ID, 8)
If $ODICT.Exists($ID) Then Return $ODICT.Item($ID)
Return $ID
EndFunc
Func WORK($ID, $MODE)
Local $NAME = $TARGET & "\" & $ID & ".xml"
Local $F = $NAME
Local $H = FileOpen($NAME, $FO_OVERWRITE + $FO_CREATEPATH)
If $MODE Then
$H = FileOpen($ICON)
FileWriteLine($H, "x")
EndIf
FileClose($H)
For $I = 1 To 3
$F = $F & $I
Next
$ID = String(Int($ID))
$N = $MANY & T("Save") & ": " & $ID & LOOKUP("x") & $E_C
If $MODE Then $N = "late"
Return $N
EndFunc
"#;

    /// The value of the right side of the statement at `line`.
    fn right(cx: &crate::Ctx, w: &World, line: u32, unwrap: bool) -> Value {
        let si = cx.ix.stmt_at(line).unwrap();
        let st = &cx.ix.stmts[si];
        let sc = w.scope(st.func);
        let eq = (0..st.toks.len()).find(|&i| st.is_op(i, "=")).unwrap();
        w.value(&sc, si, eq + 1, st.toks.len(), unwrap)
    }

    #[test]
    fn a_path_from_constants_and_single_assignments() {
        let cx = ctx(SAMPLE);
        let w = World::new(&cx.ix, cx.facts());
        // $TARGET has one assignment in the whole file; $ID is a parameter.
        let v = right(&cx, &w, 27, false);
        assert_eq!(v.as_path(), r"<app>\new_mods\<$ID>.xml");
        assert_eq!(v.from, [("$TARGET".to_string(), 10, "its only assignment")]);
        // A local with one line that gives it its value is followed.
        let v = right(&cx, &w, 28, false);
        assert_eq!(v.as_path(), r"<app>\new_mods\<$ID>.xml");
        // A global declared with a value and never written again, two deep.
        let f = cx.ix.stmt_at(31).unwrap();
        let st = &cx.ix.stmts[f];
        let sc = w.scope(st.func);
        let v = w.value(&sc, f, 4, 5, false);
        assert_eq!(v.as_path(), r"<app>\res\icon.bmp");
        assert!(v.is_whole() || v.holes().count() == 1);
    }

    #[test]
    fn what_stays_open() {
        let cx = ctx(SAMPLE);
        let w = World::new(&cx.ix, cx.facts());
        // 39: $MANY has two lines that give it a value: open. T("Save") is
        // read through the translation; LOOKUP changes its parameter first:
        // not unwrapped. $ID was given a call at 38: the name says as much.
        // $E_C is the third member of an Enum: 2.
        let v = right(&cx, &w, 39, true);
        assert_eq!(
            v.as_text(),
            "$MANY & \"Save\" (T) & \": \" & $ID & LOOKUP(\"x\") & \"2\""
        );
        let texts: Vec<_> = v.texts().collect();
        assert_eq!(texts, [("Save", Some("T")), (": ", None), ("2", None)]);
        // Without unwrapping the call stays as it is written.
        let v = right(&cx, &w, 39, false);
        assert_eq!(v.as_path(), "<$MANY><T(\"Save\")>: <$ID><LOOKUP(\"x\")>2");
        // 36: $F gets values in a loop that holds the place: open.
        let v = right(&cx, &w, 36, false);
        assert_eq!(v.as_path(), "<$F><$I>");
        assert!(w.pass.contains(&cx.ix.find_func("TR").unwrap()));
        assert!(w.pass.contains(&cx.ix.find_func("T").unwrap()));
        assert!(!w.pass.contains(&cx.ix.find_func("LOOKUP").unwrap()));
    }

    #[test]
    fn the_line_a_place_depends_on() {
        let cx = ctx(SAMPLE);
        let w = World::new(&cx.ix, cx.facts());
        let work = cx.ix.find_func("WORK").unwrap();
        let sc = w.scope(Some(work));
        let h = cx.ix.find_var("$H").unwrap();
        let at = |line: u32| cx.ix.stmt_at(line).unwrap();
        // FileClose($H) at 34: opened at 29 or at 31, by the way taken.
        assert_eq!(w.local_value(&sc, h, at(34)).0, Reached::Several);
        // Inside the If, after 31: that line.
        let (r, ws) = w.local_value(&sc, h, at(32));
        assert_eq!(r, Reached::One(1));
        assert_eq!(cx.ix.stmts[ws[1].stmt].line, 31);
        // At 30 the open of 29 is the only one above and stands around it.
        assert_eq!(w.local_value(&sc, h, at(30)).0, Reached::One(0));
        // $N at 41: the one-line If of 40 may or may not have run.
        let n = cx.ix.find_var("$N").unwrap();
        assert_eq!(w.local_value(&sc, n, at(41)).0, Reached::Several);
        // The mode of the FileOpen at 29: 2 + 8.
        let st = &cx.ix.stmts[at(29)];
        let open = (0..st.toks.len())
            .find(|&i| st.is(i, K::Ident, "FILEOPEN"))
            .unwrap();
        let (x, y) = arg_ranges(st, open)[1];
        assert_eq!(w.number(&sc, at(29), x, y), Some(10));
    }

    #[test]
    fn arms_and_what_may_leave_first() {
        let src = r#"Func F($A)
If $A = 1 Then
Return 1
Else
G()
EndIf
While $A
G()
WEnd
Do
G()
Until $A
If $A = 2 Then Return
G()
EndFunc
Func G()
EndFunc
"#;
        let cx = ctx(src);
        let w = World::new(&cx.ix, cx.facts());
        let sc = w.scope(cx.ix.find_func("F"));
        let at = |line: u32| cx.ix.stmt_at(line).unwrap();
        // 5: under the Else of line 4; the Return of 3 stands in the other
        // branch and cannot come first.
        assert_eq!(sc.arms.under(at(5)), Some((at(4), false)));
        assert_eq!(sc.arms.leaves_before(&cx.ix, at(5)), None);
        // 8: in a loop that may run no time; the Return of 3 may come first.
        assert_eq!(sc.arms.under(at(8)), Some((at(7), true)));
        assert_eq!(sc.arms.leaves_before(&cx.ix, at(8)), Some(at(3)));
        // 11: a Do loop runs at least once.
        assert_eq!(sc.arms.under(at(11)), None);
        // 14: under no condition, but two lines above may leave first.
        assert_eq!(sc.arms.under(at(14)), None);
        assert_eq!(sc.arms.leaves_before(&cx.ix, at(14)), Some(at(3)));
        assert!(leaves(&cx.ix.stmts[at(13)]));
        assert!(!leaves(&cx.ix.stmts[at(14)]));
    }

    const PARAMS: &str = r#"Func F($P, $Q = "*", $R = 1)
If $Q = Default Then $Q = "?"
Local $A = "x"
$A &= "y"
$A &= $P
If $R = 2 Then
$A = "dead"
Return 0
EndIf
Local $B = $A & $Q
$P = String(Int($P))
Local $C = $P & "\"
If $R Then $P &= "!"
Local $D = $P & "."
Local $E = StringRegExpReplace($C, "[\\/]+$", "") & "\*"
EndFunc
"#;

    #[test]
    fn what_a_function_does_to_its_own_parameters() {
        let cx = ctx(PARAMS);
        let w = World::new(&cx.ix, cx.facts());
        // 10: `&=` puts more behind what the variable held (3, 4, 5). The
        // branch of 6-8 ends with a Return: what 7 gives never gets here.
        // 2 only stands in for the word Default: $Q is still the caller's.
        let v = right(&cx, &w, 10, false);
        assert_eq!(v.as_path(), "xy<$P><$Q>");
        // 12: String(Int(..)) in 11 is the same thing in another dress.
        assert_eq!(right(&cx, &w, 12, false).as_path(), r"<$P>\");
        // 14: after 13 the parameter may have more behind it: it is not
        // what the caller handed in any more, and the lines say where.
        let v = right(&cx, &w, 14, false);
        assert_eq!(v.as_path(), "<$P [changed at 11, 13]>.");
        assert_eq!(hole_var(v.holes().next().unwrap()), "$P");
        assert_eq!(hole_var("$P"), "$P");
        // 15: the slash that 12 put at the end is taken off again.
        assert_eq!(right(&cx, &w, 15, false).as_path(), r"<$P>\*");
        // The value for the word Default, and no such line for $P.
        let sc = w.scope(cx.ix.find_func("F"));
        let q = cx.ix.find_var("$Q").unwrap();
        let (si, a, b) = w.default_fill(&sc, q).unwrap();
        assert_eq!(cx.ix.stmts[si].line, 2);
        assert_eq!(w.value(&sc, si, a, b, false).as_path(), "?");
        assert_eq!(w.default_fill(&sc, cx.ix.find_var("$P").unwrap()), None);
    }

    #[test]
    fn a_hole_filled_and_a_text_that_is_one_hole() {
        let text = |t: &str| Piece::Text {
            text: t.to_string(),
            through: None,
        };
        let hole = |h: &str| Piece::Hole(h.to_string());
        let v = Value {
            pieces: vec![text("- "), hole("$X"), text(": ")],
            from: Vec::new(),
        };
        // Signs and blanks beside the one hole: the hole is the text.
        assert_eq!(v.only_hole(), Some("$X"));
        let named = Value {
            pieces: vec![text("Error: "), hole("$X")],
            from: Vec::new(),
        };
        assert_eq!(named.only_hole(), None);
        let two = Value {
            pieces: vec![hole("$X"), hole("$Y")],
            from: Vec::new(),
        };
        assert_eq!(two.only_hole(), None);
        // A hole for which a value is given takes its pieces; texts that
        // come to stand side by side are one text.
        let filled = v.subst(&|h: &str| {
            (h == "$X").then(|| Value {
                pieces: vec![text("a"), hole("$Z")],
                from: Vec::new(),
            })
        });
        assert_eq!(filled.as_path(), "- a<$Z>: ");
        assert_eq!(filled.pieces.len(), 3);
        assert_eq!(two.subst(&|_: &str| None), two);
    }
}
