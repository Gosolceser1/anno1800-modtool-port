//! What a function of the original does with a GUI message: its Select and
//! Switch blocks, the variables that hold the message, what a global ever
//! holds, and whether message 0 (nothing happened) gets to a line.
//!
//! `GUIGetMsg` gives 0 when nothing happened. In AutoIt `0 = ""` and `0 = 0`
//! are True, and a Global without a value is "". So a Case that compares the
//! message with a global no line ever gives a control is true on every pass
//! of the loop in which nothing happened.

use std::collections::{HashMap, HashSet};

use crate::au3::{ASSIGN_OPS, Decl, Index, K, Param, Stmt, arg_ranges, params_of, writes_of};

/// What a global holds, over the whole file.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Worth {
    /// No line gives it a value: it holds "".
    Never,
    /// Every value it gets is the literal 0 or "".
    Empty,
    /// It gets its values at the top level only, and each is a number that
    /// is not 0: a constant.
    Number,
    /// It gets a value this tool cannot name: a control, a result.
    Live,
}

#[derive(Clone, Copy, Debug)]
pub struct Global {
    pub worth: Worth,
    /// The first line that declares it.
    pub declared: u32,
    /// The first line that gives it a value; 0 when none does.
    pub valued: u32,
    /// Among the values of an `Empty` one: 0, "".
    pub zero: bool,
    pub blank: bool,
}

impl Global {
    /// "never gets a value", "only ever 0 (39678)".
    pub fn says(&self) -> String {
        match self.worth {
            Worth::Never => "never gets a value".to_string(),
            Worth::Empty => {
                let what = match (self.zero, self.blank) {
                    (true, true) => "0 or \"\"",
                    (true, false) => "0",
                    _ => "\"\"",
                };
                format!("only ever {what} ({})", self.valued)
            }
            Worth::Number => format!("a number that is not 0 ({})", self.valued),
            Worth::Live => format!("gets a value ({})", self.valued),
        }
    }
    /// Is a message of 0 equal to it, by `=`?
    pub fn dead(&self) -> bool {
        matches!(self.worth, Worth::Never | Worth::Empty)
    }
}

/// What one line gives a variable.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Given {
    Nothing,
    Blank,
    Zero,
    Number,
    Other,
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

/// What the expression in the tokens `[a, b)` is, as a value given.
fn given(st: &Stmt, a: usize, b: usize) -> Given {
    if a >= b {
        return Given::Nothing;
    }
    if let Some(v) = signed_number(st, a, b) {
        return if v == 0.0 { Given::Zero } else { Given::Number };
    }
    if a + 1 == b && st.toks[a].k == K::Str {
        return if st.str_val(a).is_empty() {
            Given::Blank
        } else {
            Given::Other
        };
    }
    // `[0, "", 0]`: an array of empty values.
    if st.is_op(a, "[") && st.is_op(b - 1, "]") {
        let mut zero = false;
        for j in a + 1..b - 1 {
            match st.toks[j].k {
                K::Op if matches!(st.t(j), "," | "[" | "]") => {}
                K::Num if number(st.t(j)) == Some(0.0) => zero = true,
                K::Str if st.str_val(j).is_empty() => {}
                _ => return Given::Other,
            }
        }
        return if zero { Given::Zero } else { Given::Blank };
    }
    Given::Other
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
fn item_end(st: &Stmt, from: usize) -> usize {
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

/// One call of a function of the file.
pub struct Call {
    pub stmt: u32,
    pub name_at: u32,
    pub callee: u32,
    /// Each argument as a token range `[from, to)`.
    pub args: Vec<(u32, u32)>,
    /// For an argument that is one variable, or one variable with an index:
    /// the variable; `u32::MAX` otherwise.
    pub vars: Vec<u32>,
    /// The argument is the variable alone, without an index.
    pub bare: Vec<bool>,
}

/// Facts about the whole file that several commands share.
pub struct Facts {
    globals: HashMap<u32, Global>,
    /// The parameters of every function.
    pub params: Vec<Vec<Param>>,
    pub calls: Vec<Call>,
    /// Functions that hand back what `GUIGetMsg` gave.
    getters: HashSet<u32>,
    /// (function, variable) pairs that hold a GUI message.
    msg: HashSet<(Option<u32>, u32)>,
    /// (function, parameter number) pairs that get a message handed in.
    msg_params: HashSet<(u32, usize)>,
    /// Statements that read a message into a variable.
    reads: HashSet<u32>,
}

impl Facts {
    pub fn new(ix: &Index) -> Facts {
        let params: Vec<Vec<Param>> = ix.funcs.iter().map(|f| params_of(&f.params)).collect();
        let param_vars: Vec<Vec<u32>> = params
            .iter()
            .map(|ps| {
                ps.iter()
                    .map(|p| ix.find_var(&p.name).unwrap_or(u32::MAX))
                    .collect()
            })
            .collect();
        let mut fx = Facts {
            globals: HashMap::new(),
            params,
            calls: Vec::new(),
            getters: HashSet::new(),
            msg: HashSet::new(),
            msg_params: HashSet::new(),
            reads: HashSet::new(),
        };
        fx.read_calls(ix);
        let local_writes = fx.read_values(ix);
        fx.read_byref(ix, &param_vars, &local_writes);
        fx.read_messages(ix, &param_vars);
        fx
    }

    pub fn global(&self, var: u32) -> Option<&Global> {
        self.globals.get(&var)
    }

    /// Does this variable hold a GUI message in this function?
    pub fn is_msg(&self, func: Option<u32>, var: u32) -> bool {
        self.msg.contains(&(func, var))
    }

    /// The variables of a function that hold a GUI message, by name.
    pub fn msg_vars(&self, ix: &Index, func: Option<u32>) -> Vec<u32> {
        let mut v: Vec<u32> = self
            .msg
            .iter()
            .filter(|(f, _)| *f == func)
            .map(|(_, v)| *v)
            .collect();
        v.sort_by_key(|&v| &ix.var_names[v as usize]);
        v
    }

    /// Does the message come into this function as this parameter?
    pub fn is_msg_param(&self, func: u32, param: usize) -> bool {
        self.msg_params.contains(&(func, param))
    }

    /// Does this statement read a message into a variable?
    pub fn is_read(&self, stmt: usize) -> bool {
        self.reads.contains(&(stmt as u32))
    }

    /// Is the token a call that gives a GUI message: `GUIGetMsg(` or a
    /// function that returns what it gave?
    pub fn is_getter_at(&self, ix: &Index, st: &Stmt, i: usize) -> bool {
        if i >= st.toks.len() || st.toks[i].k != K::Ident || !st.is_op(i + 1, "(") {
            return false;
        }
        let name = st.t(i);
        name.eq_ignore_ascii_case("GUIGetMsg")
            || ix
                .func_by_name
                .get(&name.to_ascii_uppercase())
                .is_some_and(|f| self.getters.contains(f))
    }

    fn read_calls(&mut self, ix: &Index) {
        let mut upper = String::new();
        for (si, st) in ix.stmts.iter().enumerate() {
            let n = st.toks.len();
            if n < 3
                || (st.toks[0].k == K::Ident && matches!(st.head().as_str(), "FUNC" | "VOLATILE"))
            {
                continue;
            }
            for i in 0..n - 1 {
                if st.toks[i].k != K::Ident || !st.is_op(i + 1, "(") {
                    continue;
                }
                if i > 0 && st.is_op(i - 1, ".") {
                    continue;
                }
                upper.clear();
                upper.extend(st.t(i).chars().map(|c| c.to_ascii_uppercase()));
                let Some(&callee) = ix.func_by_name.get(upper.as_str()) else {
                    continue;
                };
                let args = arg_ranges(st, i);
                let mut vars = Vec::with_capacity(args.len());
                let mut bare = Vec::with_capacity(args.len());
                for &(a, b) in &args {
                    let one = a < b && st.toks[a].k == K::Var && skip_index(st, a + 1) == b;
                    vars.push(if one {
                        ix.find_var(st.t(a)).unwrap_or(u32::MAX)
                    } else {
                        u32::MAX
                    });
                    bare.push(one && a + 1 == b);
                }
                self.calls.push(Call {
                    stmt: si as u32,
                    name_at: i as u32,
                    callee,
                    args: args.iter().map(|&(a, b)| (a as u32, b as u32)).collect(),
                    vars,
                    bare,
                });
            }
        }
    }

    fn give(&mut self, var: u32, line: u32, top: bool, g: Given) {
        let e = self.globals.entry(var).or_insert(Global {
            worth: Worth::Never,
            declared: line,
            valued: 0,
            zero: false,
            blank: false,
        });
        if g == Given::Nothing {
            return;
        }
        if e.valued == 0 {
            e.valued = line;
        }
        e.worth = match (e.worth, g) {
            (Worth::Never | Worth::Empty, Given::Zero | Given::Blank) => Worth::Empty,
            (Worth::Never | Worth::Number, Given::Number) if top => Worth::Number,
            _ => Worth::Live,
        };
        e.zero |= g == Given::Zero;
        e.blank |= g == Given::Blank;
    }

    /// What every line gives the globals. Returns the (function, variable)
    /// pairs of local variables a function writes.
    fn read_values(&mut self, ix: &Index) -> HashSet<(u32, u32)> {
        let mut local_writes = HashSet::new();
        for st in &ix.stmts {
            let ws = writes_of(st);
            let Some(&(first, _)) = ws.first() else {
                continue;
            };
            let n = st.toks.len();
            let is_for = first > 0 && st.is(first - 1, K::Ident, "FOR");
            let is_enum = (0..first).any(|i| st.is(i, K::Ident, "ENUM"));
            // `Enum Step *2 $A, $B`: how the next value comes from the last.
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
            // The value an Enum counts from; None once it cannot be named.
            let mut count: Option<f64> = None;
            let mut counting = true;
            for &(p, decl) in &ws {
                let Some(var) = ix.find_var(st.t(p)) else {
                    continue;
                };
                let global = match st.func {
                    None => true,
                    Some(_) => match decl {
                        Decl::Global => true,
                        Decl::Local => false,
                        _ => ix.globals.contains(&var) && !ix.is_local_at(st.func, var, st.line),
                    },
                };
                let j = skip_index(st, p + 1);
                let has_value = j < n && st.toks[j].k == K::Op && ASSIGN_OPS.contains(&st.t(j));
                let end = if decl == Decl::None {
                    n
                } else {
                    item_end(st, j)
                };
                let mut g = if is_for {
                    Given::Other
                } else if !has_value {
                    Given::Nothing
                } else if st.t(j) != "=" {
                    Given::Other
                } else {
                    given(st, j + 1, end)
                };
                if is_enum {
                    if has_value {
                        count = signed_number(st, j + 1, end);
                        counting = count.is_some();
                    } else if counting {
                        count = Some(match (count, step.0) {
                            (None, b'*') => 1.0,
                            (None, _) => 0.0,
                            (Some(v), b'*') => v * step.1,
                            (Some(v), b'-') => v - step.1,
                            (Some(v), _) => v + step.1,
                        });
                    }
                    g = match count {
                        Some(v) if counting && v == 0.0 => Given::Zero,
                        Some(_) if counting => Given::Number,
                        _ => Given::Other,
                    };
                }
                match (global, st.func) {
                    (true, _) => self.give(var, st.line, st.func.is_none(), g),
                    (false, Some(f)) => {
                        local_writes.insert((f, var));
                    }
                    _ => {}
                }
            }
        }
        local_writes
    }

    /// A global handed to a `ByRef` parameter that the function writes gets
    /// a value there.
    fn read_byref(
        &mut self,
        ix: &Index,
        param_vars: &[Vec<u32>],
        local_writes: &HashSet<(u32, u32)>,
    ) {
        let mut may: HashSet<(u32, usize)> = HashSet::new();
        for (f, ps) in self.params.iter().enumerate() {
            for (i, p) in ps.iter().enumerate() {
                if p.byref && local_writes.contains(&(f as u32, param_vars[f][i])) {
                    may.insert((f as u32, i));
                }
            }
        }
        // A parameter handed on to a parameter that is written is written.
        loop {
            let mut changed = false;
            for c in &self.calls {
                let Some(g) = ix.stmts[c.stmt as usize].func else {
                    continue;
                };
                for (j, &var) in c.vars.iter().enumerate() {
                    if var == u32::MAX || !may.contains(&(c.callee, j)) {
                        continue;
                    }
                    let mine = (0..param_vars[g as usize].len()).find(|&i| {
                        param_vars[g as usize][i] == var && self.params[g as usize][i].byref
                    });
                    if let Some(i) = mine
                        && may.insert((g, i))
                    {
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
        }
        let mut given: Vec<(u32, u32, bool)> = Vec::new();
        for c in &self.calls {
            let st = &ix.stmts[c.stmt as usize];
            for (j, &var) in c.vars.iter().enumerate() {
                if var != u32::MAX
                    && may.contains(&(c.callee, j))
                    && ix.globals.contains(&var)
                    && !ix.is_local_at(st.func, var, st.line)
                {
                    given.push((var, st.line, st.func.is_none()));
                }
            }
        }
        for (var, line, top) in given {
            self.give(var, line, top, Given::Other);
        }
    }

    fn read_messages(&mut self, ix: &Index, param_vars: &[Vec<u32>]) {
        // Functions that return what GUIGetMsg gave: `Return GUIGetMsg(..)`.
        loop {
            let mut changed = false;
            for f in 0..ix.funcs.len() as u32 {
                if self.getters.contains(&f) {
                    continue;
                }
                let (a, b) = ix.body(f);
                let gives = ix.stmts[a..b].iter().any(|st| {
                    st.head() == "RETURN"
                        && self.is_getter_at(ix, st, 1)
                        && closing(st, 2) == Some(st.toks.len() - 1)
                });
                if gives {
                    self.getters.insert(f);
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        // `$NMSG = GUIGetMsg()`, with or without a declaring word.
        for (si, st) in ix.stmts.iter().enumerate() {
            for (p, _) in writes_of(st) {
                if st.is_op(p + 1, "=")
                    && self.is_getter_at(ix, st, p + 2)
                    && closing(st, p + 3)
                        .is_some_and(|c| c + 1 == st.toks.len() || st.is_op(c + 1, ","))
                    && let Some(var) = ix.find_var(st.t(p))
                {
                    self.msg.insert((st.func, var));
                    self.reads.insert(si as u32);
                }
            }
        }
        // A function that is handed the message holds it in that parameter.
        loop {
            let mut changed = false;
            for c in &self.calls {
                let st = &ix.stmts[c.stmt as usize];
                for (j, &var) in c.vars.iter().enumerate() {
                    if var == u32::MAX || !c.bare[j] || !self.msg.contains(&(st.func, var)) {
                        continue;
                    }
                    let Some(&pv) = param_vars[c.callee as usize].get(j) else {
                        continue;
                    };
                    if pv != u32::MAX && self.msg.insert((Some(c.callee), pv)) {
                        changed = true;
                    }
                    self.msg_params.insert((c.callee, j));
                }
            }
            if !changed {
                break;
            }
        }
    }
}

// ------------------------------------------------------------- blocks

/// One `Case` of a block: its line, and where its handler ends.
#[derive(Clone, Copy, Debug)]
pub struct Case {
    /// Statement number of the `Case` line.
    pub stmt: usize,
    /// One past the last statement of the handler.
    pub end: usize,
}

/// One Select or Switch.
#[derive(Clone, Debug)]
pub struct Block {
    /// Statement numbers of the opening and the closing line.
    pub open: usize,
    pub close: usize,
    pub switch: bool,
    pub cases: Vec<Case>,
}

/// The Select and Switch blocks among the statements `[from, to)`, in the
/// order they open.
pub fn blocks(ix: &Index, from: usize, to: usize) -> Vec<Block> {
    let mut out: Vec<Block> = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    for (i, st) in ix.stmts.iter().enumerate().take(to).skip(from) {
        if st.toks.first().is_none_or(|t| t.k != K::Ident) {
            continue;
        }
        match st.head().as_str() {
            "SELECT" | "SWITCH" => {
                stack.push(out.len());
                out.push(Block {
                    open: i,
                    close: to,
                    switch: st.head() == "SWITCH",
                    cases: Vec::new(),
                });
            }
            "CASE" => {
                if let Some(&b) = stack.last() {
                    if let Some(last) = out[b].cases.last_mut() {
                        last.end = i;
                    }
                    out[b].cases.push(Case { stmt: i, end: to });
                }
            }
            "ENDSELECT" | "ENDSWITCH" => {
                if let Some(b) = stack.pop() {
                    out[b].close = i;
                    if let Some(last) = out[b].cases.last_mut() {
                        last.end = i;
                    }
                }
            }
            // Blocks do not reach over the end of a function.
            "FUNC" | "ENDFUNC" => {
                for b in stack.drain(..) {
                    out[b].close = i;
                    if let Some(last) = out[b].cases.last_mut() {
                        last.end = i;
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// How a statement changes the nesting: it opens a block (`If .. Then`,
/// `For`, `While`, `Do`, `Select`, `Switch`, `With`), starts another branch
/// of the open block (`Else`, `ElseIf`, `Case`), or closes it.
pub fn block_effect(st: &Stmt) -> (bool, bool, bool) {
    if st.toks.first().is_none_or(|t| t.k != K::Ident) {
        return (false, false, false);
    }
    let head = st.head();
    let last_is_then = st.is(st.toks.len() - 1, K::Ident, "THEN");
    let opens = matches!(
        head.as_str(),
        "SELECT" | "SWITCH" | "FOR" | "WHILE" | "DO" | "WITH"
    ) || (head == "IF" && last_is_then);
    let branch = matches!(head.as_str(), "ELSE" | "ELSEIF" | "CASE");
    let closes = matches!(
        head.as_str(),
        "ENDIF" | "ENDSELECT" | "ENDSWITCH" | "NEXT" | "WEND" | "UNTIL" | "ENDWITH"
    );
    (opens, branch, closes)
}

/// The statement that closes the block opened at `open`.
pub fn block_end(ix: &Index, open: usize) -> usize {
    let mut depth = 0i32;
    for (i, st) in ix.stmts.iter().enumerate().skip(open) {
        let (opens, _, closes) = block_effect(st);
        if opens {
            depth += 1;
        }
        if closes {
            depth -= 1;
            if depth <= 0 {
                return i;
            }
        }
    }
    ix.stmts.len() - 1
}

// ------------------------------------------------------ message 0

/// What a condition is when the message is 0.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tri {
    True,
    False,
    /// False as long as the variable the message is compared with holds a
    /// control: the usual Case.
    Control,
    /// It depends on something else than the message.
    Open,
}

/// One side of a comparison.
enum Side {
    Msg,
    Num(f64),
    NoText,
    Dead(u32),
    Const(u32),
    Var(u32),
    Other,
}

impl Side {
    fn var(&self) -> Option<u32> {
        match self {
            Side::Dead(v) | Side::Const(v) | Side::Var(v) => Some(*v),
            _ => None,
        }
    }
}

/// A condition judged for message 0.
#[derive(Clone, Debug)]
pub struct Verdict {
    pub tri: Tri,
    /// The globals without a value that make it true.
    pub dead: Vec<u32>,
    /// The variables the message is compared with, in order.
    pub against: Vec<u32>,
    /// It tests the message at all.
    pub tests_msg: bool,
    /// `Case Else`.
    pub is_else: bool,
}

pub struct Judge<'a> {
    pub ix: &'a Index,
    pub fx: &'a Facts,
}

impl Judge<'_> {
    fn side(&self, st: &Stmt, a: usize, b: usize) -> Side {
        let (a, b) = unbracket(st, a, b);
        if a >= b {
            return Side::Other;
        }
        if let Some(n) = signed_number(st, a, b) {
            return Side::Num(n);
        }
        match st.toks[a].k {
            K::Str if a + 1 == b => {
                if st.str_val(a).is_empty() {
                    Side::NoText
                } else {
                    Side::Other
                }
            }
            K::Var if skip_index(st, a + 1) == b => {
                let Some(var) = self.ix.find_var(st.t(a)) else {
                    return Side::Other;
                };
                if a + 1 == b && self.fx.is_msg(st.func, var) {
                    return Side::Msg;
                }
                if self.ix.is_local_at(st.func, var, st.line) {
                    return Side::Var(var);
                }
                match self.fx.global(var) {
                    Some(g) if g.dead() => Side::Dead(var),
                    Some(g) if g.worth == Worth::Number && a + 1 == b => Side::Const(var),
                    _ => Side::Var(var),
                }
            }
            _ => Side::Other,
        }
    }

    /// The message (0) compared with the other side: `0 <op> other`.
    fn against(&self, op: &str, other: Side, v: &mut Verdict) -> Tri {
        let yes = |b: bool| if b { Tri::True } else { Tri::False };
        v.against.extend(other.var());
        match other {
            Side::Num(n) => match op {
                "=" | "==" => yes(n == 0.0),
                "<>" => yes(n != 0.0),
                "<" => yes(0.0 < n),
                ">" => yes(0.0 > n),
                "<=" => yes(0.0 <= n),
                ">=" => yes(0.0 >= n),
                _ => Tri::Open,
            },
            Side::NoText => match op {
                "=" => Tri::True,
                "<>" => Tri::False,
                _ => Tri::Open,
            },
            Side::Dead(var) => {
                let g = self.fx.global(var).copied();
                // 0 against "" or 0: `=` is True either way; `==` compares as
                // text, and "0" is not "".
                let tri = match op {
                    "=" => Tri::True,
                    "<>" => Tri::False,
                    "==" if g.is_some_and(|g| g.zero && !g.blank && g.worth == Worth::Empty) => {
                        Tri::True
                    }
                    _ => Tri::Open,
                };
                if tri == Tri::True {
                    v.dead.push(var);
                }
                tri
            }
            Side::Const(_) => match op {
                "=" | "==" => Tri::False,
                "<>" => Tri::True,
                _ => Tri::Open,
            },
            Side::Var(_) => match op {
                "=" | "==" => Tri::Control,
                _ => Tri::Open,
            },
            Side::Msg | Side::Other => Tri::Open,
        }
    }

    /// One condition without `And`/`Or` at its top: a comparison, a value.
    fn atom(&self, st: &Stmt, a: usize, b: usize, v: &mut Verdict) -> Tri {
        let (a, b) = unbracket(st, a, b);
        if a >= b {
            return Tri::Open;
        }
        if st.is(a, K::Ident, "NOT") {
            // `Not` binds tighter than a comparison: `Not $A = $B` is
            // `(Not $A) = $B`.
            if top_level(st, a + 1, b, is_compare).is_some() {
                self.mark_msg(st, a, b, v);
                return Tri::Open;
            }
            return match self.cond_in(st, a + 1, b, v) {
                Tri::True => Tri::False,
                Tri::False => Tri::True,
                _ => Tri::Open,
            };
        }
        let Some(p) = top_level(st, a, b, is_compare) else {
            // A value alone: true when it is not 0.
            return match self.side(st, a, b) {
                Side::Msg => {
                    v.tests_msg = true;
                    Tri::False
                }
                Side::Num(n) => {
                    if n != 0.0 {
                        Tri::True
                    } else {
                        Tri::False
                    }
                }
                _ => {
                    self.mark_msg(st, a, b, v);
                    Tri::Open
                }
            };
        };
        let op = st.t(p);
        let left = self.side(st, a, p);
        let right = self.side(st, p + 1, b);
        match (left, right) {
            (Side::Msg, Side::Msg) => {
                v.tests_msg = true;
                Tri::Open
            }
            (Side::Msg, other) => {
                v.tests_msg = true;
                self.against(op, other, v)
            }
            (other, Side::Msg) => {
                v.tests_msg = true;
                let turned = match op {
                    "<" => ">",
                    ">" => "<",
                    "<=" => ">=",
                    ">=" => "<=",
                    o => o,
                };
                self.against(turned, other, v)
            }
            _ => {
                self.mark_msg(st, a, b, v);
                Tri::Open
            }
        }
    }

    /// Notes that the tokens use the message somewhere, as in a call.
    fn mark_msg(&self, st: &Stmt, a: usize, b: usize, v: &mut Verdict) {
        if self.uses_msg(st, a, b) {
            v.tests_msg = true;
        }
    }

    /// Do the tokens `[a, b)` name a message variable?
    pub fn uses_msg(&self, st: &Stmt, a: usize, b: usize) -> bool {
        (a..b.min(st.toks.len())).any(|i| {
            st.toks[i].k == K::Var
                && self
                    .ix
                    .find_var(st.t(i))
                    .is_some_and(|var| self.fx.is_msg(st.func, var))
        })
    }

    fn cond_in(&self, st: &Stmt, a: usize, b: usize, v: &mut Verdict) -> Tri {
        let (a, b) = unbracket(st, a, b);
        // `And` and `Or` have the same rank and are taken from the left
        // (AutoIt help, Language Reference, Operators).
        let mut cuts: Vec<usize> = Vec::new();
        let mut from = a;
        while let Some(p) = top_level(st, from, b, |s, i| {
            s.is(i, K::Ident, "AND") || s.is(i, K::Ident, "OR")
        }) {
            cuts.push(p);
            from = p + 1;
        }
        if cuts.is_empty() {
            return self.atom(st, a, b, v);
        }
        let mut start = a;
        let mut acc: Option<Tri> = None;
        let mut joiner = "";
        for &c in cuts.iter().chain(std::iter::once(&b)) {
            let t = self.atom(st, start, c, v);
            acc = Some(match (acc, joiner) {
                (None, _) => t,
                (Some(x), "OR") => or(x, t),
                (Some(x), _) => and(x, t),
            });
            if c < b {
                joiner = if st.is(c, K::Ident, "OR") {
                    "OR"
                } else {
                    "AND"
                };
            }
            start = c + 1;
        }
        acc.unwrap_or(Tri::Open)
    }

    /// The condition in the tokens `[a, b)` of a statement, for message 0.
    pub fn cond(&self, st: &Stmt, a: usize, b: usize) -> Verdict {
        let mut v = Verdict {
            tri: Tri::Open,
            dead: Vec::new(),
            against: Vec::new(),
            tests_msg: false,
            is_else: false,
        };
        v.tri = self.cond_in(st, a, b, &mut v);
        if v.tri != Tri::True {
            v.dead.clear();
        }
        v
    }

    /// A `Case` line of a block, for message 0.
    pub fn case(&self, block: &Block, case: &Case) -> Verdict {
        let st = &self.ix.stmts[case.stmt];
        let n = st.toks.len();
        let mut v = Verdict {
            tri: Tri::Open,
            dead: Vec::new(),
            against: Vec::new(),
            tests_msg: false,
            is_else: false,
        };
        if n == 2 && st.is(1, K::Ident, "ELSE") {
            v.is_else = true;
            return v;
        }
        if !block.switch {
            return self.cond(st, 1, n);
        }
        // Switch: each value of the Case against the subject.
        let open = &self.ix.stmts[block.open];
        let subject = matches!(self.side(open, 1, open.toks.len()), Side::Msg);
        if !subject {
            return v;
        }
        v.tests_msg = true;
        let mut from = 1;
        let mut acc = Tri::False;
        loop {
            let end = item_end(st, from);
            let one = if top_level(st, from, end, |s, i| s.is(i, K::Ident, "TO")).is_some() {
                Tri::Open
            } else {
                let side = self.side(st, from, end);
                self.against("=", side, &mut v)
            };
            acc = or(acc, one);
            if end >= n {
                break;
            }
            from = end + 1;
        }
        v.tri = acc;
        if v.tri != Tri::True {
            v.dead.clear();
        }
        v
    }
}

fn or(a: Tri, b: Tri) -> Tri {
    use Tri::*;
    match (a, b) {
        (True, _) | (_, True) => True,
        (Open, _) | (_, Open) => Open,
        (Control, _) | (_, Control) => Control,
        _ => False,
    }
}

fn and(a: Tri, b: Tri) -> Tri {
    use Tri::*;
    match (a, b) {
        (False, _) | (_, False) => False,
        (Control, _) | (_, Control) => Control,
        (Open, _) | (_, Open) => Open,
        _ => True,
    }
}

fn is_compare(st: &Stmt, i: usize) -> bool {
    st.toks[i].k == K::Op && matches!(st.t(i), "=" | "==" | "<>" | "<" | ">" | "<=" | ">=")
}

/// The first token in `[a, b)` outside brackets for which `want` holds.
fn top_level(st: &Stmt, a: usize, b: usize, want: impl Fn(&Stmt, usize) -> bool) -> Option<usize> {
    let mut depth = 0i32;
    for i in a..b.min(st.toks.len()) {
        if st.toks[i].k == K::Op {
            match st.t(i) {
                "(" | "[" => {
                    depth += 1;
                    continue;
                }
                ")" | "]" => {
                    depth -= 1;
                    continue;
                }
                _ => {}
            }
        }
        if depth == 0 && want(st, i) {
            return Some(i);
        }
    }
    None
}

/// Takes away brackets that wrap the whole range.
fn unbracket(st: &Stmt, mut a: usize, mut b: usize) -> (usize, usize) {
    while a < b && st.is_op(a, "(") && closing(st, a) == Some(b - 1) {
        a += 1;
        b -= 1;
    }
    (a, b)
}

// ---------------------------------------------------------- the way

/// What lies between the read of the message and a line.
#[derive(Clone, Debug, Default)]
pub struct Reach {
    /// The statement that reads the message before the line.
    pub read: Option<usize>,
    /// A statement message 0 does not get past, when that is sure.
    pub stop: Option<usize>,
    /// Statements on the way that use the message and may leave first.
    pub leave: Vec<usize>,
    /// How many more statements on the way may leave first.
    pub other_leaves: usize,
    /// Branch lines the line stands in (`If`, `ElseIf`, `Else`, `Case`),
    /// from the outside in, with what each is at message 0.
    pub inside: Vec<(usize, Tri)>,
    /// Statements on the way that use the message, in order.
    pub uses: Vec<usize>,
}

const LEAVES: &[&str] = &["CONTINUELOOP", "EXITLOOP", "RETURN", "EXIT"];

impl Judge<'_> {
    /// Does the statement leave the loop pass or the function, as its own
    /// line or after `If .. Then`? Returns the token where the word stands.
    fn leaves_at(st: &Stmt) -> Option<usize> {
        let at = if st.is(0, K::Ident, "IF") {
            (1..st.toks.len()).find(|&i| st.is(i, K::Ident, "THEN"))? + 1
        } else {
            0
        };
        (at < st.toks.len()
            && st.toks[at].k == K::Ident
            && LEAVES.iter().any(|w| st.t(at).eq_ignore_ascii_case(w)))
        .then_some(at)
    }

    /// Can something in the statements `[a, b)` leave the pass of the loop
    /// around them? `Return` and `Exit` at any depth; `ContinueLoop` and
    /// `ExitLoop` when no inner loop takes them.
    fn may_leave(&self, a: usize, b: usize) -> bool {
        let mut loops = 0i32;
        for st in &self.ix.stmts[a..b] {
            match st.head().as_str() {
                "WHILE" | "FOR" | "DO" => loops += 1,
                "WEND" | "NEXT" | "UNTIL" => loops -= 1,
                _ => {}
            }
            if let Some(at) = Self::leaves_at(st) {
                let word = st.t(at).to_ascii_uppercase();
                if loops <= 0 || word == "RETURN" || word == "EXIT" {
                    return true;
                }
            }
        }
        false
    }

    /// A closed `If` block `[open, close]` on the way: is message 0 sure to
    /// leave in it (True), may it (Open), or not (False)?
    fn if_block_leaves(&self, open: usize, close: usize) -> Tri {
        // The branches: (line of the branch, first statement, one past last).
        let mut branches: Vec<(usize, usize, usize)> = Vec::new();
        let mut depth = 0i32;
        let mut start = open;
        for (i, st) in self.ix.stmts.iter().enumerate().take(close).skip(open + 1) {
            let (opens, branch, closes) = block_effect(st);
            if closes {
                depth -= 1;
            }
            if branch && depth == 0 {
                branches.push((start, start + 1, i));
                start = i;
            }
            if opens {
                depth += 1;
            }
        }
        branches.push((start, start + 1, close));
        let mut may = false;
        for (line, a, b) in branches {
            let st = &self.ix.stmts[line];
            let n = st.toks.len();
            let tri = match st.head().as_str() {
                "ELSE" => Tri::True,
                _ => self.cond(st, 1, n.saturating_sub(1)).tri,
            };
            if tri == Tri::False {
                continue;
            }
            // A leaving line that stands straight in the branch.
            let mut depth = 0i32;
            let mut straight = false;
            for s in &self.ix.stmts[a..b] {
                let (opens, _, closes) = block_effect(s);
                if closes {
                    depth -= 1;
                }
                if depth == 0 && !s.is(0, K::Ident, "IF") && Self::leaves_at(s).is_some() {
                    straight = true;
                }
                if opens {
                    depth += 1;
                }
            }
            if tri == Tri::True {
                return if straight {
                    Tri::True
                } else if may || self.may_leave(a, b) {
                    Tri::Open
                } else {
                    Tri::False
                };
            }
            may |= self.may_leave(a, b);
        }
        if may { Tri::Open } else { Tri::False }
    }

    /// What lies between the read of the message and the statement `at`,
    /// inside the statements `[lo, hi)` of its function.
    pub fn reach(&self, lo: usize, at: usize) -> Reach {
        let stmts = &self.ix.stmts;
        let mut r = Reach {
            read: (lo..at).rev().find(|&i| self.fx.is_read(i)),
            ..Reach::default()
        };
        let from = r.read.map_or(lo, |i| i + 1);
        let mut level = 0i32;
        // Walking back over the earlier branches of a block the line is in.
        let mut skipping = false;
        let mut closed_end = at;
        // The branch line the line stands under, and the earlier branches of
        // the same block, until the line that opens the block is met.
        let mut under: Option<usize> = None;
        let mut earlier: Vec<usize> = Vec::new();
        // The line is itself a branch line (`Case`, `ElseIf`, `Else`): the
        // question is whether message 0 gets to try it.
        let mut own = false;
        if at < stmts.len() && block_effect(&stmts[at]).1 {
            under = Some(at);
            skipping = true;
            own = true;
        }
        for i in (from..at).rev() {
            let st = &stmts[i];
            let (opens, branch, closes) = block_effect(st);
            if closes {
                if level == 0 {
                    closed_end = i;
                }
                level += 1;
                continue;
            }
            if opens && level > 0 {
                level -= 1;
                if level == 0 && !skipping {
                    // A block that stands before the line, on its way.
                    let uses = (i..=closed_end).any(|k| {
                        let s = &stmts[k];
                        self.uses_msg(s, 0, s.toks.len())
                    });
                    if uses {
                        r.uses.push(i);
                    }
                    let leaves = if st.head() == "IF" {
                        self.if_block_leaves(i, closed_end)
                    } else if self.may_leave(i + 1, closed_end) {
                        Tri::Open
                    } else {
                        Tri::False
                    };
                    match leaves {
                        Tri::True => r.stop = Some(i),
                        Tri::False => {}
                        _ if uses => r.leave.push(i),
                        _ => r.other_leaves += 1,
                    }
                }
                continue;
            }
            if opens {
                // A block the line stands in.
                self.ancestor(i, under.take(), own, &earlier, &mut r);
                earlier.clear();
                skipping = false;
                own = false;
                continue;
            }
            if branch {
                if level == 0 {
                    if skipping {
                        earlier.push(i);
                    } else {
                        under = Some(i);
                        skipping = true;
                    }
                }
                continue;
            }
            if level > 0 || skipping {
                continue;
            }
            // A line on the way.
            let n = st.toks.len();
            let uses = self.uses_msg(st, 0, n);
            if uses {
                r.uses.push(i);
            }
            let Some(at_word) = Self::leaves_at(st) else {
                continue;
            };
            if at_word == 0 {
                // It leaves without a condition: nothing gets past it.
                r.stop = Some(i);
                continue;
            }
            match self.cond(st, 1, at_word - 1).tri {
                Tri::True => r.stop = Some(i),
                Tri::False => {}
                _ if uses => r.leave.push(i),
                _ => r.other_leaves += 1,
            }
        }
        r.leave.reverse();
        r.uses.reverse();
        r.inside.reverse();
        r
    }

    /// A block the line stands in: `open` is its first line, `under` the
    /// branch line above the line (`own`: the line itself), `earlier` the
    /// branch lines before that.
    fn ancestor(
        &self,
        open: usize,
        under: Option<usize>,
        own: bool,
        earlier: &[usize],
        r: &mut Reach,
    ) {
        let stmts = &self.ix.stmts;
        let st = &stmts[open];
        let head = st.head();
        let cond_of = |i: usize| -> Tri {
            let s = &stmts[i];
            let n = s.toks.len();
            match s.head().as_str() {
                "IF" | "ELSEIF" => self.cond(s, 1, n.saturating_sub(1)).tri,
                _ => Tri::Open,
            }
        };
        match head.as_str() {
            "IF" => {
                let first = cond_of(open);
                match under {
                    None => {
                        r.inside.push((open, first));
                        if first == Tri::False {
                            r.stop = Some(open);
                        }
                    }
                    Some(b) => {
                        // An earlier branch that is true takes message 0.
                        if first == Tri::True {
                            r.stop = Some(open);
                        }
                        for &e in earlier {
                            if cond_of(e) == Tri::True {
                                r.stop = Some(e);
                            }
                        }
                        let mine = if stmts[b].head() == "ELSE" {
                            Tri::Open
                        } else {
                            cond_of(b)
                        };
                        if !own {
                            r.inside.push((b, mine));
                            if mine == Tri::False {
                                r.stop = Some(b);
                            }
                        }
                    }
                }
            }
            "SELECT" | "SWITCH" => {
                let Some(b) = under else {
                    return;
                };
                // The block as a whole, to judge its Cases.
                let hi = (open..stmts.len())
                    .find(|&i| i > b && matches!(stmts[i].head().as_str(), "FUNC" | "ENDFUNC"))
                    .unwrap_or(stmts.len());
                let all = blocks(self.ix, open, hi);
                let Some(block) = all.first() else {
                    return;
                };
                for c in &block.cases {
                    let v = self.case(block, c);
                    if c.stmt < b {
                        if v.tri == Tri::True {
                            r.stop = Some(c.stmt);
                        }
                    } else if c.stmt == b && !own {
                        let tri = if v.is_else { Tri::Open } else { v.tri };
                        r.inside.push((b, tri));
                        if tri == Tri::False {
                            r.stop = Some(b);
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"Global Const $EVENT_CLOSE = + -3
Global $BTSAVE, $BTGONE, $BTZERO = 0, $BTLIST[3], $BTBYREF, $BTTWICE = ""
Global Enum $E_FIRST, $E_SECOND
Func BUILD()
$BTSAVE = GUICtrlCreateButton("Save", 1, 1)
$BTLIST[0] = GUICtrlCreateButton("A", 1, 1)
FILL($BTBYREF)
$BTTWICE = 0
EndFunc
Func FILL(ByRef $OUT)
$OUT = GUICtrlCreateButton("B", 1, 1)
EndFunc
Func GETMSG()
Return GUIGetMsg()
EndFunc
Func LOOP()
While 1
Local $NMSG = GETMSG()
If HELPER($NMSG) Then ContinueLoop
Select
Case $NMSG = $EVENT_CLOSE
Return
Case $NMSG = $BTSAVE
SAVE()
Case $NMSG = $BTGONE
GONE()
Case $NMSG = $BTZERO Or $NMSG = $BTSAVE
ZERO()
Case $NMSG = $BTGONE And $X > 1
Case Else
ELSEWISE()
EndSelect
WEnd
EndFunc
Func HELPER($M)
Switch $M
Case $BTSAVE, $BTLIST[1]
Return 1
Case $E_SECOND
Case $E_FIRST, 7
Return 2
EndSwitch
EndFunc
Func GUARDED()
While 1
$MSG = GUIGetMsg()
If Not $MSG Then ContinueLoop
If $MSG = $BTGONE Then GONE()
Select
Case $MSG = $BTGONE
EndSelect
WEnd
EndFunc
Func NESTED()
Do
$MSG = GUIGetMsg()
If $MSG <> 0 Then
Switch $MSG
Case $BTGONE
EndSwitch
Else
Sleep(10)
EndIf
If $MSG = 0 Then
Sleep(10)
ContinueLoop
EndIf
GONE()
Until 0
EndFunc
"#;

    fn parts() -> (Index, Facts) {
        let ix = Index::parse(SAMPLE);
        let fx = Facts::new(&ix);
        (ix, fx)
    }

    fn worth(ix: &Index, fx: &Facts, name: &str) -> Worth {
        fx.global(ix.find_var(name).unwrap()).unwrap().worth
    }

    #[test]
    fn what_a_global_ever_holds() {
        let (ix, fx) = parts();
        assert_eq!(worth(&ix, &fx, "EVENT_CLOSE"), Worth::Number);
        assert_eq!(worth(&ix, &fx, "BTSAVE"), Worth::Live);
        assert_eq!(worth(&ix, &fx, "BTGONE"), Worth::Never);
        assert_eq!(worth(&ix, &fx, "BTZERO"), Worth::Empty);
        // An element gets a control: the array is not empty.
        assert_eq!(worth(&ix, &fx, "BTLIST"), Worth::Live);
        // Handed to a ByRef parameter that is written.
        assert_eq!(worth(&ix, &fx, "BTBYREF"), Worth::Live);
        // "" in the declaration and 0 in a function: empty all the same.
        let twice = fx.global(ix.find_var("BTTWICE").unwrap()).unwrap();
        assert_eq!(
            (twice.worth, twice.zero, twice.blank),
            (Worth::Empty, true, true)
        );
        assert_eq!(twice.says(), "only ever 0 or \"\" (2)");
        // The first member of an Enum is 0, the second is not.
        assert_eq!(worth(&ix, &fx, "E_FIRST"), Worth::Empty);
        assert_eq!(worth(&ix, &fx, "E_SECOND"), Worth::Number);
        let gone = fx.global(ix.find_var("BTGONE").unwrap()).unwrap();
        assert_eq!((gone.declared, gone.valued), (2, 0));
        assert_eq!(gone.says(), "never gets a value");
    }

    #[test]
    fn which_variables_hold_the_message() {
        let (ix, fx) = parts();
        let f = |n: &str| ix.find_func(n);
        let v = |n: &str| ix.find_var(n).unwrap();
        // Through a function that returns what GUIGetMsg gave.
        assert!(fx.is_msg(f("LOOP"), v("NMSG")));
        // Handed in as a parameter.
        assert!(fx.is_msg(f("HELPER"), v("M")));
        assert!(fx.is_msg_param(f("HELPER").unwrap(), 0));
        assert!(fx.is_msg(f("GUARDED"), v("MSG")));
        assert!(!fx.is_msg(f("BUILD"), v("NMSG")));
        assert!(!fx.is_msg(f("FILL"), v("OUT")));
    }

    #[test]
    fn cases_at_message_0() {
        let (ix, fx) = parts();
        let j = Judge { ix: &ix, fx: &fx };
        let (a, b) = ix.body(ix.find_func("LOOP").unwrap());
        let bl = blocks(&ix, a, b);
        assert_eq!(bl.len(), 1);
        let got: Vec<(u32, Tri, usize, bool)> = bl[0]
            .cases
            .iter()
            .map(|c| {
                let v = j.case(&bl[0], c);
                (ix.stmts[c.stmt].line, v.tri, v.dead.len(), v.is_else)
            })
            .collect();
        assert_eq!(
            got,
            [
                (21, Tri::False, 0, false),
                (23, Tri::Control, 0, false),
                (25, Tri::True, 1, false),
                (27, Tri::True, 1, false),
                // And with something else: it depends on that.
                (29, Tri::Open, 0, false),
                (30, Tri::Open, 0, true),
            ]
        );
        // The handler of the Case at 25 is the one line 26.
        let c = bl[0].cases[2];
        assert_eq!((ix.stmts[c.stmt + 1].line, ix.stmts[c.end].line), (26, 27));
        // Switch on the message: each value against it.
        let (a, b) = ix.body(ix.find_func("HELPER").unwrap());
        let bl = blocks(&ix, a, b);
        let got: Vec<(u32, Tri)> = bl[0]
            .cases
            .iter()
            .map(|c| (ix.stmts[c.stmt].line, j.case(&bl[0], c).tri))
            .collect();
        assert_eq!(got, [(37, Tri::Control), (39, Tri::False), (40, Tri::True)]);
    }

    #[test]
    fn does_message_0_get_there() {
        let (ix, fx) = parts();
        let j = Judge { ix: &ix, fx: &fx };
        let line = |r: Option<usize>| r.map(|i| ix.stmts[i].line);
        let at = |l: u32| ix.stmt_at(l).unwrap();
        // LOOP: only a call stands between the read and the Select.
        let (lo, _) = ix.body(ix.find_func("LOOP").unwrap());
        let r = j.reach(lo, at(20));
        assert_eq!(line(r.read), Some(18));
        assert_eq!(r.stop, None);
        let leave: Vec<u32> = r.leave.iter().map(|&i| ix.stmts[i].line).collect();
        assert_eq!(leave, [19]);
        // Inside the handler of the Case at 25: under a Case that is true.
        let r = j.reach(lo, at(26));
        assert_eq!(r.stop, None);
        assert_eq!(
            r.inside
                .iter()
                .map(|&(i, t)| (ix.stmts[i].line, t))
                .collect::<Vec<_>>(),
            [(25, Tri::True)]
        );
        // Inside the handler of the Case at 27: the Case at 25 takes 0 first.
        assert_eq!(line(j.reach(lo, at(28)).stop), Some(25));
        // Under a Case that is false at 0.
        assert_eq!(line(j.reach(lo, at(22)).stop), Some(21));
        // A Case line itself: the Cases above it decide, not its own text.
        let r = j.reach(lo, at(25));
        assert!(r.stop.is_none() && r.inside.is_empty());
        assert_eq!(line(j.reach(lo, at(27)).stop), Some(25));
        // GUARDED: `If Not $MSG Then ContinueLoop` stops message 0.
        let (lo, _) = ix.body(ix.find_func("GUARDED").unwrap());
        let r = j.reach(lo, at(49));
        assert_eq!((line(r.read), line(r.stop)), (Some(46), Some(47)));
        // NESTED: inside `If $MSG <> 0 Then`.
        let (lo, _) = ix.body(ix.find_func("NESTED").unwrap());
        assert_eq!(line(j.reach(lo, at(58)).stop), Some(57));
        // In the Else of it message 0 does arrive.
        assert_eq!(line(j.reach(lo, at(62)).stop), None);
        // After a closed block that leaves at 0.
        assert_eq!(line(j.reach(lo, at(68)).stop), Some(64));
    }

    #[test]
    fn conditions() {
        let (ix, fx) = parts();
        let j = Judge { ix: &ix, fx: &fx };
        let st = &ix.stmts[ix.stmt_at(47).unwrap()];
        // `Not $MSG`
        assert_eq!(j.cond(st, 1, 3).tri, Tri::True);
        let st = &ix.stmts[ix.stmt_at(48).unwrap()];
        let v = j.cond(st, 1, 4);
        assert_eq!(v.tri, Tri::True);
        assert_eq!(ix.var_names[v.dead[0] as usize], "BTGONE");
        assert!(v.tests_msg);
        assert_eq!(or(Tri::Control, Tri::Open), Tri::Open);
        assert_eq!(and(Tri::Control, Tri::Open), Tri::Control);
        assert_eq!(and(Tri::True, Tri::Open), Tri::Open);
        assert_eq!(number("0x10"), Some(16.0));
    }
}
