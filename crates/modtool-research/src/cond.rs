//! What a condition of the original gives when the values of some of its
//! parts are known, and whether a place can run at all.
//!
//! A part is known when it is a literal, or when the one who asks says so:
//! a global that only ever holds the value it is declared with, a parameter
//! that gets the same value at every call. Everything else leaves the
//! condition open: nothing is guessed.

use std::cell::RefCell;
use std::collections::HashMap;

use crate::au3::{Index, K, Stmt, item_end, show_number, signed_number};
use crate::expr::{ArmKind, Arms, strip_brackets, then_at};

/// A value that stands in the source.
#[derive(Clone, Debug, PartialEq)]
pub enum Lit {
    Num(f64),
    Text(String),
    Bool(bool),
}

impl Lit {
    /// What an `If` makes of it: 0, "" and False are false (AutoIt help,
    /// Language Reference, Datatypes: "Only an empty string ("") will be a
    /// Boolean False").
    pub fn truth(&self) -> bool {
        match self {
            Lit::Num(n) => *n != 0.0,
            Lit::Text(t) => !t.is_empty(),
            Lit::Bool(b) => *b,
        }
    }

    /// As it would stand in the source.
    pub fn show(&self) -> String {
        match self {
            Lit::Num(n) => show_number(*n),
            Lit::Text(t) => format!("\"{t}\""),
            Lit::Bool(true) => "True".to_string(),
            Lit::Bool(false) => "False".to_string(),
        }
    }
}

/// The literal in the tokens `[a, b)`: a number, a text, True or False.
pub fn literal(st: &Stmt, a: usize, b: usize) -> Option<Lit> {
    if let Some(n) = signed_number(st, a, b) {
        return Some(Lit::Num(n));
    }
    if a + 1 != b {
        return None;
    }
    if st.toks[a].k == K::Str {
        return Some(Lit::Text(st.str_val(a)));
    }
    if st.is(a, K::Ident, "TRUE") {
        return Some(Lit::Bool(true));
    }
    if st.is(a, K::Ident, "FALSE") {
        return Some(Lit::Bool(false));
    }
    None
}

/// The number a text is taken as in a comparison with a number: "" is 0,
/// a text that is a number is that number. Any other text is left open.
fn as_number(t: &str) -> Option<f64> {
    let t = t.trim();
    if t.is_empty() {
        return Some(0.0);
    }
    t.bytes()
        .all(|c| c.is_ascii_digit() || c == b'.' || c == b'-')
        .then(|| t.parse::<f64>().ok())
        .flatten()
}

/// A comparison of two known values, as AutoIt makes it: numbers by value,
/// texts without regard to case except with `==`. A number against a text
/// is compared as numbers ("mixed comparisons are usually made
/// numerically", AutoIt help, Language Reference, Operators); `==` compares
/// both as texts.
pub fn compare(l: &Lit, op: &str, r: &Lit) -> Option<bool> {
    use std::cmp::Ordering::{Equal, Greater, Less};
    let ord = match (l, r) {
        (Lit::Num(x), Lit::Num(y)) => x.partial_cmp(y)?,
        (Lit::Text(x), Lit::Text(y)) if op == "==" => x.cmp(y),
        (Lit::Text(x), Lit::Text(y)) => x.to_lowercase().cmp(&y.to_lowercase()),
        (Lit::Bool(x), Lit::Bool(y)) => x.cmp(y),
        (Lit::Num(x), Lit::Text(y)) | (Lit::Text(y), Lit::Num(x)) if op == "==" => {
            // Both as texts: a whole number is written without a fraction.
            if x.fract() != 0.0 {
                return None;
            }
            return Some(show_number(*x) == *y);
        }
        (Lit::Num(x), Lit::Text(y)) => x.partial_cmp(&as_number(y)?)?,
        (Lit::Text(x), Lit::Num(y)) => as_number(x)?.partial_cmp(y)?,
        _ => return None,
    };
    Some(match op {
        "=" | "==" => ord == Equal,
        "<>" => ord != Equal,
        "<" => ord == Less,
        ">" => ord == Greater,
        "<=" => ord != Greater,
        ">=" => ord != Less,
        _ => return None,
    })
}

fn is_compare(st: &Stmt, i: usize) -> bool {
    st.toks[i].k == K::Op && matches!(st.t(i), "=" | "==" | "<>" | "<" | ">" | "<=" | ">=")
}

/// What the condition in the tokens `[a, b)` gives. `known(x, y)` says what
/// the tokens `[x, y)` hold when that is sure; literals are read here.
/// None: it depends on something that is not known.
pub fn decide(
    st: &Stmt,
    a: usize,
    b: usize,
    known: &dyn Fn(usize, usize) -> Option<Lit>,
) -> Option<bool> {
    let (a, b) = strip_brackets(st, a, b);
    if a >= b {
        return None;
    }
    // `And`, `Or` and the comparisons outside brackets.
    let mut depth = 0i32;
    let mut cuts: Vec<(usize, bool)> = Vec::new();
    let mut cmps: Vec<usize> = Vec::new();
    for i in a..b {
        match st.toks[i].k {
            K::Op => match st.t(i) {
                "(" | "[" => depth += 1,
                ")" | "]" => depth -= 1,
                _ if depth == 0 && is_compare(st, i) => cmps.push(i),
                _ => {}
            },
            K::Ident if depth == 0 => {
                if st.t(i).eq_ignore_ascii_case("And") {
                    cuts.push((i, true));
                } else if st.t(i).eq_ignore_ascii_case("Or") {
                    cuts.push((i, false));
                }
            }
            _ => {}
        }
    }
    if let Some(&(_, and)) = cuts.first() {
        // `And` and `Or` have the same rank and are taken from the left;
        // a mix of both is left open.
        if cuts.iter().any(|c| c.1 != and) {
            return None;
        }
        let mut from = a;
        let mut all_known = true;
        for end in cuts.iter().map(|c| c.0).chain([b]) {
            match decide(st, from, end, known) {
                // One part false decides an And, one part true an Or.
                Some(v) if v != and => return Some(v),
                Some(_) => {}
                None => all_known = false,
            }
            from = end + 1;
        }
        return all_known.then_some(and);
    }
    let value = |x: usize, y: usize| -> Option<Lit> {
        let (x, y) = strip_brackets(st, x, y);
        if x >= y {
            return None;
        }
        literal(st, x, y).or_else(|| known(x, y))
    };
    if st.is(a, K::Ident, "NOT") {
        // `Not` binds tighter than a comparison: `Not $A = $B` is
        // `(Not $A) = $B`. That is left open.
        if !cmps.is_empty() {
            return None;
        }
        return decide(st, a + 1, b, known).map(|v| !v);
    }
    match cmps[..] {
        [] => value(a, b).map(|v| v.truth()),
        [op] => compare(&value(a, op)?, st.t(op), &value(op + 1, b)?),
        _ => None,
    }
}

/// Why a place never runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// The condition of this line is never true.
    False,
    /// The condition of this earlier branch of the same block is always
    /// true: the branch of the place is never taken.
    Taken,
    /// This line above always leaves the function first.
    Leaves,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Never {
    /// The statement that decides it.
    pub stmt: usize,
    pub how: How,
}

/// One value of a `Case` of a `Switch` against the subject: `5`, `1 To 3`.
fn switch_item(
    subject: &Lit,
    st: &Stmt,
    a: usize,
    b: usize,
    value: &dyn Fn(usize, usize) -> Option<Lit>,
) -> Option<bool> {
    let mut depth = 0i32;
    let mut to = None;
    for i in a..b {
        match st.toks[i].k {
            K::Op => match st.t(i) {
                "(" | "[" => depth += 1,
                ")" | "]" => depth -= 1,
                _ => {}
            },
            K::Ident if depth == 0 && st.t(i).eq_ignore_ascii_case("To") => to = Some(i),
            _ => {}
        }
    }
    match to {
        Some(t) => {
            let lo = compare(subject, ">=", &value(a, t)?)?;
            let hi = compare(subject, "<=", &value(t + 1, b)?)?;
            Some(lo && hi)
        }
        None => compare(subject, "=", &value(a, b)?),
    }
}

/// The branches of one run of statements (the body of a function, a
/// stretch of top-level code) judged with what is known: literals, and
/// what `known(statement, x, y)` says the tokens `[x, y)` hold.
pub struct Ruled<'a> {
    ix: &'a Index,
    arms: &'a Arms,
    known: &'a dyn Fn(usize, usize, usize) -> Option<Lit>,
    /// The arms of each block in order, by the statement that opens it.
    blocks: HashMap<usize, Vec<u32>>,
    /// What the line of an arm says about it, once asked.
    taken: RefCell<HashMap<u32, Option<bool>>>,
    /// Does the block hold a `ContinueCase`, once asked.
    continues: RefCell<HashMap<usize, bool>>,
    /// The lines that always leave: a `Return` or an `Exit` without a
    /// condition, or behind a one-line `If` that is always true.
    pub leaving: Vec<usize>,
}

impl<'a> Ruled<'a> {
    /// Over the statements `[a, b)`, which `arms` was made for.
    pub fn new(
        ix: &'a Index,
        arms: &'a Arms,
        a: usize,
        b: usize,
        known: &'a dyn Fn(usize, usize, usize) -> Option<Lit>,
    ) -> Ruled<'a> {
        let mut blocks: HashMap<usize, Vec<u32>> = HashMap::new();
        for (k, arm) in arms.all().iter().enumerate().skip(1) {
            blocks.entry(arm.open).or_default().push(k as u32);
        }
        let mut r = Ruled {
            ix,
            arms,
            known,
            blocks,
            taken: RefCell::new(HashMap::new()),
            continues: RefCell::new(HashMap::new()),
            leaving: Vec::new(),
        };
        for (i, s) in ix.stmts.iter().enumerate().take(b).skip(a) {
            let leaves = |at: usize| s.is(at, K::Ident, "RETURN") || s.is(at, K::Ident, "EXIT");
            let always = match then_at(s) {
                Some(t) => leaves(t + 1) && r.dec(i, 1, t) == Some(true),
                None => leaves(0),
            };
            if always {
                r.leaving.push(i);
            }
        }
        r
    }

    fn dec(&self, si: usize, a: usize, b: usize) -> Option<bool> {
        decide(&self.ix.stmts[si], a, b, &|x, y| (self.known)(si, x, y))
    }

    fn value(&self, si: usize, a: usize, b: usize) -> Option<Lit> {
        let st = &self.ix.stmts[si];
        let (a, b) = strip_brackets(st, a, b);
        if a >= b {
            return None;
        }
        literal(st, a, b).or_else(|| (self.known)(si, a, b))
    }

    /// What the line of an arm says about it: Some(false), its condition
    /// is never true; Some(true), always. None: open, or a line without a
    /// condition (`Else`, `Case Else`, `For`).
    pub fn taken(&self, a: u32) -> Option<bool> {
        if let Some(t) = self.taken.borrow().get(&a) {
            return *t;
        }
        let t = self.read_taken(a);
        self.taken.borrow_mut().insert(a, t);
        t
    }

    fn read_taken(&self, a: u32) -> Option<bool> {
        let ix = self.ix;
        let arm = self.arms.arm(a);
        if arm.open == usize::MAX {
            return None;
        }
        let (head, open) = (arm.head, arm.open);
        let st = &ix.stmts[head];
        let n = st.toks.len();
        match st.head().as_str() {
            "IF" | "ELSEIF" if n > 2 && st.is(n - 1, K::Ident, "THEN") => self.dec(head, 1, n - 1),
            "WHILE" => self.dec(head, 1, n),
            "CASE" if n == 2 && st.is(1, K::Ident, "ELSE") => None,
            "CASE" if ix.stmts[open].is(0, K::Ident, "SELECT") => self.dec(head, 1, n),
            "CASE" if ix.stmts[open].is(0, K::Ident, "SWITCH") => {
                let subject = self.value(open, 1, ix.stmts[open].toks.len())?;
                let mut from = 1;
                let mut all_known = true;
                while from < n {
                    let end = item_end(st, from);
                    match switch_item(&subject, st, from, end, &|x, y| self.value(head, x, y)) {
                        Some(true) => return Some(true),
                        Some(false) => {}
                        None => all_known = false,
                    }
                    from = end + 1;
                }
                all_known.then_some(false)
            }
            _ => None,
        }
    }

    /// `ContinueCase` runs the next Case whatever its line says: in a block
    /// that holds one, no Case is ruled out.
    fn continues(&self, open: usize) -> bool {
        if let Some(c) = self.continues.borrow().get(&open) {
            return *c;
        }
        let ix = self.ix;
        let c = self.blocks.get(&open).is_some_and(|arms| {
            arms.iter().any(|&o| {
                let o = self.arms.arm(o);
                ix.stmts[o.head..o.end.min(ix.stmts.len())]
                    .iter()
                    .any(|s| (0..s.toks.len()).any(|i| s.is(i, K::Ident, "CONTINUECASE")))
            })
        });
        self.continues.borrow_mut().insert(open, c);
        c
    }

    /// Is the arm never entered, whatever is around it: its own line is
    /// never true, or an earlier branch of its block is always taken?
    /// `own`: judge its own line too (not for a place in that line: the
    /// condition is looked at before the branch is taken).
    pub fn arm_never(&self, a: u32, own: bool) -> Option<Never> {
        let ix = self.ix;
        let arm = self.arms.arm(a);
        if a == 0 || arm.open == usize::MAX {
            return None;
        }
        if ix.stmts[arm.head].is(0, K::Ident, "CASE") && self.continues(arm.open) {
            return None;
        }
        let judged = matches!(arm.kind, ArmKind::Branch | ArmKind::Loop);
        if judged && own && self.taken(a) == Some(false) {
            return Some(Never {
                stmt: arm.head,
                how: How::False,
            });
        }
        if arm.kind == ArmKind::Branch && arm.head != arm.open {
            for &o in self.blocks.get(&arm.open).map_or(&[][..], Vec::as_slice) {
                let other = self.arms.arm(o);
                if other.head >= arm.head {
                    break;
                }
                if other.kind == ArmKind::Branch && self.taken(o) == Some(true) {
                    return Some(Never {
                        stmt: other.head,
                        how: How::Taken,
                    });
                }
            }
        }
        None
    }

    /// Can the place at token `tok` of statement `stmt` never run? Looked
    /// at: the one-line `If` the place stands behind; every `If`, `ElseIf`,
    /// `Else`, `Case` and `While` around it; and the lines above it, in
    /// the blocks around it, that always leave.
    pub fn never_runs(&self, stmt: usize, tok: usize) -> Option<Never> {
        let arms = self.arms;
        let st = &self.ix.stmts[stmt];
        if let Some(t) = then_at(st)
            && tok > t
            && self.dec(stmt, 1, t) == Some(false)
        {
            return Some(Never {
                stmt,
                how: How::False,
            });
        }
        let mine = arms.of(stmt);
        // A line above that always leaves, in a block around the place.
        for &l in &self.leaving {
            if l >= stmt {
                break;
            }
            if arms.within(mine, arms.of(l)) {
                return Some(Never {
                    stmt: l,
                    how: How::Leaves,
                });
            }
        }
        let mut a = mine;
        while a != 0 && a != u32::MAX {
            let arm = arms.arm(a);
            let in_head = arm.head == stmt && arm.head != arm.open;
            if let Some(nv) = self.arm_never(a, !in_head) {
                return Some(nv);
            }
            a = arm.parent;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::ctx;

    /// `$ON` is 1 and `$OFF` is 0 wherever they stand.
    fn known(ix: &Index, si: usize, x: usize, y: usize) -> Option<Lit> {
        let st = &ix.stmts[si];
        if x + 1 != y {
            return None;
        }
        match st.t(x).to_ascii_uppercase().as_str() {
            "$ON" => Some(Lit::Num(1.0)),
            "$OFF" => Some(Lit::Num(0.0)),
            "$NAME" => Some(Lit::Text("abc".to_string())),
            "$UNSET" => Some(Lit::Text(String::new())),
            _ => None,
        }
    }

    #[test]
    fn conditions_with_known_parts() {
        let says = |cond: &str| {
            let text = format!("If {cond} Then");
            let (toks, _) = crate::au3::tokenize(&text);
            let st = Stmt {
                line: 1,
                text,
                toks,
                func: None,
            };
            let n = st.toks.len();
            decide(&st, 1, n - 1, &|x, y| {
                (x + 1 == y)
                    .then(|| match st.t(x).to_ascii_uppercase().as_str() {
                        "$ON" => Some(Lit::Num(1.0)),
                        "$OFF" => Some(Lit::Num(0.0)),
                        "$NAME" => Some(Lit::Text("abc".to_string())),
                        "$UNSET" => Some(Lit::Text(String::new())),
                        _ => None,
                    })
                    .flatten()
            })
        };
        assert_eq!(says("$OFF = 1"), Some(false));
        assert_eq!(says("$ON = 1"), Some(true));
        assert_eq!(says("$ON"), Some(true));
        assert_eq!(says("Not $ON"), Some(false));
        assert_eq!(says("$A = 1"), None);
        // One false part decides an And, one true part an Or.
        assert_eq!(says("$A.Count <> 0 And $OFF = 1"), Some(false));
        assert_eq!(says("$A = 2 Or $ON = 1"), Some(true));
        assert_eq!(says("$A = 2 And $ON = 1"), None);
        assert_eq!(says("$A = 2 And $ON = 1 Or $OFF"), None);
        // Texts: without regard to case, except with `==`.
        assert_eq!(says("$NAME = \"ABC\""), Some(true));
        assert_eq!(says("$NAME == \"ABC\""), Some(false));
        // A global without a value is "": equal to 0 by `=`, not by `==`.
        assert_eq!(says("$UNSET = 0"), Some(true));
        assert_eq!(says("$UNSET = 1"), Some(false));
        assert_eq!(says("$UNSET == 0"), Some(false));
        assert_eq!(says("$UNSET"), Some(false));
        // A text that is no number against a number: left open.
        assert_eq!(says("$NAME = 0"), None);
        // `Not $A = $B` is `(Not $A) = $B`: left open.
        assert_eq!(says("Not $ON = 1"), None);
        assert_eq!(says("Not ($ON = 1)"), Some(false));
        assert_eq!(says("($OFF = 1)"), Some(false));
        assert_eq!(says("$ON > 0"), Some(true));
        assert_eq!(says("1 < $ON < 3"), None);
    }

    const SAMPLE: &str = "\
Func F($A)
If $OFF = 1 Then G(1)
If $A Then G(2)
If $A And $OFF Then
G(3)
ElseIf $ON Then
G(4)
ElseIf $A Then
G(5)
Else
G(6)
EndIf
Switch $ON
Case 0, 2 To 5
G(7)
Case 1
G(8)
Case Else
G(9)
EndSwitch
Select
Case $A
G(10)
Case $OFF
G(11)
EndSelect
While $OFF
G(12)
WEnd
For $I = 1 To 3
If $ON Then Return
G(13)
Next
G(14)
Switch $ON
Case 1
G(17)
ContinueCase
Case 2
G(18)
Case 3
G(19)
EndSwitch
If $ON Then Return G(15)
G(16)
EndFunc
Func G($N)
EndFunc
";

    #[test]
    fn places_that_never_run() {
        let cx = ctx(SAMPLE);
        let ix = &cx.ix;
        let (a, b) = ix.body(ix.find_func("F").unwrap());
        let arms = Arms::new(ix, a, b);
        // Each call `G(n)`: the line that rules it out, and how.
        let known = |s: usize, x: usize, y: usize| known(ix, s, x, y);
        let ruled = Ruled::new(ix, &arms, a, b, &known);
        let mut got: Vec<(String, Option<(u32, How)>)> = Vec::new();
        for (si, st) in ix.stmts.iter().enumerate().take(b).skip(a) {
            for i in 0..st.toks.len() {
                if st.is(i, K::Ident, "G") && st.is_op(i + 1, "(") {
                    let n = ruled.never_runs(si, i);
                    got.push((
                        st.t(i + 2).to_string(),
                        n.map(|n| (ix.stmts[n.stmt].line, n.how)),
                    ));
                }
            }
        }
        let want: Vec<(&str, Option<(u32, How)>)> = vec![
            ("1", Some((2, How::False))),
            ("2", None),
            ("3", Some((4, How::False))),
            ("4", None),
            ("5", Some((6, How::Taken))),
            ("6", Some((6, How::Taken))),
            ("7", Some((14, How::False))),
            ("8", None),
            ("9", Some((16, How::Taken))),
            ("10", None),
            ("11", Some((24, How::False))),
            ("12", Some((27, How::False))),
            ("13", Some((31, How::Leaves))),
            // The `Return` in the loop is not taken as leaving before line
            // 34: only lines of the blocks around a place are looked at.
            // Line 35 always leaves; the call in that line itself runs.
            ("14", None),
            // `ContinueCase` runs the next Case whatever its value is: no
            // Case of that block is ruled out.
            ("17", None),
            ("18", None),
            ("19", None),
            ("15", None),
            ("16", Some((44, How::Leaves))),
        ];
        let got: Vec<(&str, Option<(u32, How)>)> =
            got.iter().map(|(n, w)| (n.as_str(), *w)).collect();
        assert_eq!(got, want);
    }
}
