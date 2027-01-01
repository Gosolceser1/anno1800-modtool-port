//! Commands about the message loops of the original: `idle`, `at`.

use std::collections::BTreeSet;
use std::fmt::Write;

use crate::au3::{Index, K, Stmt, closing};
use crate::expr::Arms;
use crate::flow::{Block, Facts, Judge, Reach, Tri, Verdict, block_effect, block_end, blocks};
use crate::{Ctx, clip};

/// `$NAME` of a variable.
pub fn var(ix: &Index, v: u32) -> String {
    format!("${}", ix.var_names[v as usize])
}

/// "Select" or "Switch $NMSG", as the block's first line says it.
pub fn block_name(ix: &Index, b: &Block) -> String {
    clip(&ix.stmts[b.open].text, 60)
}

/// The statement numbers of the own code.
pub fn own_range(ix: &Index) -> (usize, usize) {
    (
        ix.stmts.partition_point(|s| s.line < ix.own_from),
        ix.stmts.len(),
    )
}

/// The first statement of the function a statement stands in (after the
/// `Func` line), or the first own statement at the top level.
pub fn floor(ix: &Index, st: &Stmt) -> usize {
    match st.func {
        Some(f) => ix.body(f).0,
        None => own_range(ix).0,
    }
}

/// Is the statement nothing but one `GUICtrlSet...(..)` call?
pub fn plain_set(st: &Stmt) -> bool {
    let n = st.toks.len();
    n >= 3
        && st.toks[0].k == K::Ident
        && st.t(0).len() > 10
        && st.t(0)[..10].eq_ignore_ascii_case("GUICtrlSet")
        && st.is_op(1, "(")
        && closing(st, 1) == Some(n - 1)
}

/// The message variable a block tests: the subject of a Switch, or the
/// first message variable in the Cases of a Select.
pub fn tested_var(ix: &Index, fx: &Facts, b: &Block) -> Option<u32> {
    let find = |st: &Stmt| {
        (0..st.toks.len()).find_map(|i| {
            (st.toks[i].k == K::Var)
                .then(|| ix.find_var(st.t(i)))
                .flatten()
                .filter(|&v| fx.is_msg(st.func, v))
        })
    };
    if b.switch {
        return find(&ix.stmts[b.open]);
    }
    b.cases.iter().find_map(|c| find(&ix.stmts[c.stmt]))
}

/// Which parameter of the function this variable is.
fn param_number(fx: &Facts, ix: &Index, func: Option<u32>, v: u32) -> Option<usize> {
    let f = func?;
    fx.params[f as usize]
        .iter()
        .position(|p| p.name == ix.var_names[v as usize])
}

/// The callers that hand a message in as parameter `p` of `f`: for each the
/// statement of the call and the line that stops message 0 before it.
fn handers(j: &Judge, f: u32, p: usize) -> Vec<(usize, Option<usize>)> {
    let (ix, fx) = (j.ix, j.fx);
    let mut out = Vec::new();
    for c in fx.calls.iter().filter(|c| c.callee == f) {
        let st = &ix.stmts[c.stmt as usize];
        let is_msg = c.bare.get(p) == Some(&true) && fx.is_msg(st.func, c.vars[p]);
        if !is_msg {
            continue;
        }
        let r = j.reach(floor(ix, st), c.stmt as usize);
        out.push((c.stmt as usize, r.stop));
    }
    out
}

/// "NAME 123" for a statement.
fn place(ix: &Index, stmt: usize) -> String {
    let st = &ix.stmts[stmt];
    format!("{} {}", ix.func_name_at(st.line), st.line)
}

/// A line of the way as text; a block with its last line.
fn way_line(ix: &Index, i: usize) -> String {
    let st = &ix.stmts[i];
    if block_effect(st).0 {
        let end = block_end(ix, i);
        format!(
            "{}-{}: {}",
            st.line,
            ix.stmts[end].line,
            clip(&st.text, 100)
        )
    } else {
        format!("{}: {}", st.line, clip(&st.text, 110))
    }
}

/// Why message 0 does not get past the statement `s`.
fn stop_reason(ix: &Index, r: &Reach, s: usize) -> &'static str {
    let st = &ix.stmts[s];
    let under = r.inside.iter().find(|&&(i, _)| i == s);
    match (st.head().as_str(), under) {
        ("CASE", Some(_)) => "it stands under a Case that is false at message 0",
        ("CASE", None) => "a Case above it is true at message 0 and takes it",
        (_, Some(_)) => "it stands under a condition that is false at message 0",
        ("IF", None) if block_effect(st).0 => "a block above it leaves at message 0",
        ("IF" | "ELSEIF", None) => "a line above it leaves at message 0",
        _ => "a line above it leaves",
    }
}

/// The lines that say how message 0 gets to a statement, or does not.
/// `all`: every line on the way that uses the message, those that may leave
/// marked `*`; otherwise only those that may leave.
fn reach_lines(
    j: &Judge,
    func: Option<u32>,
    msg: Option<u32>,
    r: &Reach,
    max: usize,
    all: bool,
) -> Vec<String> {
    let (ix, fx) = (j.ix, j.fx);
    let mut out = Vec::new();
    let param = msg.and_then(|v| param_number(fx, ix, func, v));
    let by_param = r.read.is_none() && param.is_some();
    if let (true, Some(p), Some(f), Some(v)) = (by_param, param, func, msg) {
        let hs = handers(j, f, p);
        let (stopped, open): (Vec<_>, Vec<_>) = hs.iter().partition(|(_, s)| s.is_some());
        out.push(format!(
            "the message is parameter {} ({}); {}",
            p + 1,
            var(ix, v),
            if hs.len() == 1 {
                "1 caller hands it in".to_string()
            } else {
                format!("{} callers hand it in", hs.len())
            }
        ));
        let list = |v: &[&(usize, Option<usize>)]| {
            let mut s: Vec<String> = v.iter().take(max).map(|(c, _)| place(ix, *c)).collect();
            if v.len() > max {
                s.push(format!("+{} more", v.len() - max));
            }
            s.join(", ")
        };
        if !open.is_empty() {
            out.push(format!(
                "  nothing sure stops message 0 before the call in {}: {}",
                open.len(),
                list(&open)
            ));
        }
        if !stopped.is_empty() {
            out.push(format!(
                "  message 0 is stopped before the call in {}: {}",
                stopped.len(),
                list(&stopped)
            ));
        }
    }
    if let Some(s) = r.stop {
        out.push(format!(
            "message 0 does not get here: {}",
            stop_reason(ix, r, s)
        ));
        out.push(format!("  {}", way_line(ix, s)));
        return out;
    }
    let list: &[usize] = if all { &r.uses } else { &r.leave };
    let none = r.leave.is_empty() && r.other_leaves == 0;
    // Only lines that do not use the message may leave: they are counted,
    // not listed.
    let only_others = r.leave.is_empty() && r.other_leaves > 0;
    let others = if r.other_leaves == 1 {
        "1 line leaves first, under a condition without the message".to_string()
    } else {
        format!(
            "one of {} lines leaves first, under a condition without the message",
            r.other_leaves
        )
    };
    let star = if only_others {
        others.as_str()
    } else if all {
        "a line marked * leaves first"
    } else {
        "one of these leaves first"
    };
    match (r.read, by_param) {
        (Some(read), _) if none => out.push(format!(
            "message 0 gets here on every pass: nothing between the read ({}) and here can leave",
            ix.stmts[read].line
        )),
        (Some(read), _) => out.push(format!(
            "message 0 gets here unless {star} (between the read at {} and here){}",
            ix.stmts[read].line,
            if list.is_empty() { "" } else { ":" }
        )),
        (None, true) if none => {
            out.push("inside this function nothing before here can leave".into());
        }
        (None, true) => out.push(format!(
            "inside this function message 0 gets here unless {star}{}",
            if list.is_empty() { "" } else { ":" }
        )),
        _ => {
            out.push(
                "the line stands before the first read of the message in this function".into(),
            );
            return out;
        }
    }
    for &i in list.iter().take(max) {
        let mark = match (all, r.leave.contains(&i)) {
            (true, true) => "* ",
            (true, false) => "  ",
            _ => "",
        };
        out.push(format!("  {mark}{}", way_line(ix, i)));
    }
    if list.len() > max {
        out.push(format!(
            "  ... {} more (--max {})",
            list.len() - max,
            list.len()
        ));
    }
    if r.other_leaves > 0 && !only_others {
        out.push(format!(
            "  + {} more that may leave, under a condition without the message",
            r.other_leaves
        ));
    }
    for &(i, t) in &r.inside {
        let what = match t {
            Tri::True => "true at message 0",
            Tri::False => "false at message 0",
            Tri::Control => "true only for its control",
            Tri::Open => "depends on something else",
        };
        out.push(format!("  under {}  ({what})", way_line(ix, i)));
    }
    out
}

/// Why a Case is true at message 0: "$BTPUBGH never gets a value".
pub fn why(ix: &Index, fx: &Facts, v: &Verdict) -> String {
    let mut seen: Vec<u32> = Vec::new();
    let mut parts = Vec::new();
    for &d in &v.dead {
        if seen.contains(&d) {
            continue;
        }
        seen.push(d);
        if let Some(g) = fx.global(d) {
            parts.push(format!("{} {}", var(ix, d), g.says()));
        }
    }
    parts.join("; ")
}

/// One block with a Case that is true at message 0.
pub struct Found<'a> {
    pub block: &'a Block,
    pub verdicts: Vec<Verdict>,
    /// The first Case that is true because of a global without a value.
    pub first: usize,
    /// A Case before it that is true at message 0 for another reason.
    pub taken: Option<usize>,
}

pub fn find_idle<'a>(j: &Judge, all: &'a [Block]) -> Vec<Found<'a>> {
    let mut found = Vec::new();
    for b in all {
        let verdicts: Vec<Verdict> = b.cases.iter().map(|c| j.case(b, c)).collect();
        let Some(first) = verdicts
            .iter()
            .position(|v| v.tri == Tri::True && !v.dead.is_empty())
        else {
            continue;
        };
        let taken = verdicts[..first].iter().position(|v| v.tri == Tri::True);
        found.push(Found {
            block: b,
            verdicts,
            first,
            taken,
        });
    }
    found
}

/// `If` and `ElseIf` lines that are true at message 0 because they compare
/// the message with a global without a value.
pub fn idle_ifs(j: &Judge, from: usize, to: usize) -> Vec<(usize, Verdict)> {
    let mut ifs = Vec::new();
    for i in from..to {
        let st = &j.ix.stmts[i];
        if st.toks.len() < 4 || !(st.is(0, K::Ident, "IF") || st.is(0, K::Ident, "ELSEIF")) {
            continue;
        }
        let Some(then) = (1..st.toks.len()).find(|&k| st.is(k, K::Ident, "THEN")) else {
            continue;
        };
        let v = j.cond(st, 1, then);
        if v.tri == Tri::True && !v.dead.is_empty() && v.tests_msg {
            ifs.push((i, v));
        }
    }
    ifs
}

fn lines_word(n: usize) -> String {
    if n == 1 {
        "1 line".to_string()
    } else {
        format!("{n} lines")
    }
}

pub fn idle(cx: &Ctx, only: Option<&str>, out: &mut String) {
    let ix = &cx.ix;
    let fx = cx.facts();
    let j = Judge { ix, fx };
    let max = cx.max.unwrap_or(8);
    let (from, to) = own_range(ix);
    let all = blocks(ix, from, to);
    let mut found = find_idle(&j, &all);
    let mut ifs = idle_ifs(&j, from, to);
    if let Some(name) = only {
        let key = name.trim().to_ascii_uppercase();
        let exact = ix.find_func(&key);
        let keep = |st: &Stmt| match exact {
            Some(f) => st.func == Some(f),
            None => ix.func_name_at(st.line).contains(&key),
        };
        found.retain(|f| keep(&ix.stmts[f.block.open]));
        ifs.retain(|(i, _)| keep(&ix.stmts[*i]));
    }
    w!(
        out,
        "{} a Case that is true when the message is 0 (nothing happened),",
        if found.len() == 1 {
            "1 Select/Switch block has".to_string()
        } else {
            format!("{} Select/Switch blocks have", found.len())
        }
    );
    w!(
        out,
        "because it compares the message with a global that no line of the file gives a value (\"\")"
    );
    w!(
        out,
        "or only ever 0 or \"\". 0 = \"\" and 0 = 0 are True; a Select or Switch takes the first true Case."
    );
    w!(
        out,
        "Whether message 0 gets to the block: what this tool can see. It does not follow what a\n\
         called function returns at message 0; read the lines it names.\n"
    );
    for f in &found {
        let b = f.block;
        let open = &ix.stmts[b.open];
        let func = open.func;
        let (name, a, z) = match func {
            Some(fi) => {
                let fu = &ix.funcs[fi as usize];
                (fu.name.as_str(), fu.start, fu.end)
            }
            None => ("<top level>", 0, 0),
        };
        w!(
            out,
            "{name} {a}-{z}  {} {}-{}, {} cases",
            block_name(ix, b),
            open.line,
            ix.stmts[b.close].line,
            b.cases.len()
        );
        let c = b.cases[f.first];
        let cst = &ix.stmts[c.stmt];
        w!(
            out,
            "  {}  case {}: {}",
            cst.line,
            f.first + 1,
            clip(&cst.text, 110)
        );
        w!(out, "         {}", why(ix, fx, &f.verdicts[f.first]));
        if let Some(t) = f.taken {
            let tst = &ix.stmts[b.cases[t].stmt];
            w!(
                out,
                "  but the Case at {} is true at message 0 before it: {}",
                tst.line,
                clip(&tst.text, 90)
            );
        }
        let r = j.reach(floor(ix, open), b.open);
        let msg = tested_var(ix, fx, b);
        for l in reach_lines(&j, func, msg, &r, max, false) {
            w!(out, "  {l}");
        }
        // The handler.
        let body: Vec<&Stmt> = (c.stmt + 1..c.end).map(|i| &ix.stmts[i]).collect();
        let real: Vec<&&Stmt> = body.iter().filter(|s| !plain_set(s)).collect();
        if body.is_empty() {
            w!(
                out,
                "  handler: empty - nothing runs, and no Case below it is tried"
            );
        } else {
            let span = if body.len() == 1 {
                body[0].line.to_string()
            } else {
                format!("{}-{}", body[0].line, body[body.len() - 1].line)
            };
            let kind = match (real.len(), body.len()) {
                (0, 1) => "a plain GUICtrlSet* call".to_string(),
                (0, _) => "all plain GUICtrlSet* calls".to_string(),
                (r, _) => format!("{r} of them not plain GUICtrlSet* calls:"),
            };
            w!(out, "  handler {span}: {}, {kind}", lines_word(body.len()));
            for s in real.iter().take(max) {
                w!(out, "    {}: {}", s.line, clip(&s.text, 110));
            }
            if real.len() > max {
                w!(
                    out,
                    "    ... {} more (--max {})",
                    real.len() - max,
                    real.len()
                );
            }
        }
        // What it starves.
        let later = &f.verdicts[f.first + 1..];
        let same: Vec<usize> = (0..later.len())
            .filter(|&k| later[k].tri == Tri::True)
            .collect();
        let maybe = later
            .iter()
            .filter(|v| v.tri == Tri::Open && !v.is_else)
            .count();
        let els = later.iter().position(|v| v.is_else);
        if same.is_empty() && maybe == 0 && els.is_none() {
            w!(
                out,
                "  starves: nothing - no later Case can be true at message 0"
            );
        } else {
            let mut parts = Vec::new();
            if !same.is_empty() {
                let list: Vec<String> = same
                    .iter()
                    .take(max)
                    .map(|&k| {
                        let cs = &ix.stmts[b.cases[f.first + 1 + k].stmt];
                        let names: BTreeSet<String> =
                            later[k].dead.iter().map(|&d| var(ix, d)).collect();
                        let names: Vec<String> = names.into_iter().collect();
                        format!("{} {}", cs.line, names.join(" "))
                    })
                    .collect();
                let rest = if same.len() > max {
                    format!(", +{} more", same.len() - max)
                } else {
                    String::new()
                };
                parts.push(format!(
                    "{} later cases that are true at message 0 too and so never run ({}{rest})",
                    same.len(),
                    list.join(", ")
                ));
            }
            if maybe > 0 {
                parts.push(format!(
                    "{maybe} later cases that test something besides the message"
                ));
            }
            if let Some(k) = els {
                parts.push(format!(
                    "Case Else at {}",
                    ix.stmts[b.cases[f.first + 1 + k].stmt].line
                ));
            }
            w!(out, "  starves at message 0: {}", parts.join("; "));
        }
        w!(out, "");
    }
    if !ifs.is_empty() {
        w!(
            out,
            "{} If lines are true at message 0 for the same reason:",
            ifs.len()
        );
        for (i, v) in &ifs {
            let st = &ix.stmts[*i];
            let r = j.reach(floor(ix, st), *i);
            let stop = match r.stop {
                Some(s) => format!("message 0 is stopped at {}", ix.stmts[s].line),
                None => match r.leave.len() + r.other_leaves {
                    0 => "message 0 gets to it on every pass".to_string(),
                    1 => "nothing sure stops message 0 before it (1 line may leave first)".into(),
                    n => format!(
                        "nothing sure stops message 0 before it ({n} lines may leave first)"
                    ),
                },
            };
            w!(
                out,
                "  {}  {:<22} {}",
                st.line,
                ix.func_name_at(st.line),
                clip(&st.text, 90)
            );
            w!(out, "         {}; {stop}", why(ix, fx, v));
        }
    }
}

/// Every block around a statement, outermost first, one line each: the
/// line that opens it (`If`, `For`, `While`, `Do`, `With`, `Select`,
/// `Switch`) and, under it, the branch the statement stands in when that is
/// a later one (`ElseIf`, `Else`, `Case`). `[from, to)` are the statements
/// the blocks are looked for in: a function body, or the whole file.
fn blocks_around(ix: &Index, si: usize, from: usize, to: usize, out: &mut String) {
    let st = &ix.stmts[si];
    if let Some(f) = st.func {
        let fu = &ix.funcs[f as usize];
        if st.line == fu.start || si >= to {
            let which = if st.line == fu.start { "first" } else { "last" };
            w!(
                out,
                "BLOCKS around the line: none - it is the {which} line of the function"
            );
            return;
        }
    }
    let arms = Arms::new(ix, from, to);
    let mut chain = Vec::new();
    let mut a = arms.of(si);
    while a != 0 && a != u32::MAX {
        let arm = *arms.arm(a);
        chain.push(arm);
        a = arm.parent;
    }
    chain.reverse();
    let (opens, _, closes) = block_effect(st);
    let line_of = |i: usize| ix.stmts[i.min(ix.stmts.len() - 1)].line;
    if chain.is_empty() && !opens {
        let when = match st.func {
            Some(_) => "it runs whenever the function gets as far as it",
            None => "no condition and no loop stands around it",
        };
        w!(out, "BLOCKS around the line: none - {when}");
        return;
    }
    w!(
        out,
        "BLOCKS around the line, outermost first (each with its own line; `..` the line that \
         closes it):"
    );
    for arm in &chain {
        let open = &ix.stmts[arm.open];
        let end = block_end(ix, arm.open);
        let mark = |i: usize| if i == si { "   <- the line" } else { "" };
        w!(
            out,
            "  {:>5}  {:<60} .. {}{}",
            open.line,
            clip(&open.text, 60),
            line_of(end),
            mark(arm.open)
        );
        if arm.head == arm.open {
            continue;
        }
        // A later branch of that block.
        let head = &ix.stmts[arm.head];
        let all = branch_lines(ix, arm.open);
        let nr = match all.iter().position(|&b| b == arm.head) {
            // The lines under `If` are its first branch.
            Some(k) if open.head() == "IF" => {
                format!("branch {} of {}, ", k + 2, all.len() + 1)
            }
            Some(k) => format!("case {} of {}, ", k + 1, all.len()),
            None => String::new(),
        };
        let runs = if arm.end > arm.head + 1 {
            format!("runs {}-{}", line_of(arm.head + 1), line_of(arm.end - 1))
        } else {
            "holds no line".to_string()
        };
        w!(
            out,
            "  {:>5}      {:<56} {nr}{runs}{}",
            head.line,
            clip(&head.text, 56),
            mark(arm.head)
        );
    }
    if opens {
        w!(
            out,
            "  {:>5}  {:<60} .. {}   <- the line: it opens this block",
            st.line,
            clip(&st.text, 60),
            line_of(block_end(ix, si))
        );
    } else if closes {
        w!(
            out,
            "  the line closes a block; the list is what stands around that block"
        );
    }
}

/// The `ElseIf`, `Else` and `Case` lines of the block opened at `open`.
fn branch_lines(ix: &Index, open: usize) -> Vec<usize> {
    let mut depth = 0i32;
    let mut found = Vec::new();
    for (i, st) in ix.stmts.iter().enumerate().skip(open) {
        let (opens, branch, closes) = block_effect(st);
        if opens {
            depth += 1;
        } else if closes {
            depth -= 1;
            if depth <= 0 {
                break;
            }
        } else if branch && depth == 1 {
            found.push(i);
        }
    }
    found
}

/// A line outside every function: where it stands in the code that runs
/// when the program starts, and the top-level lines round it.
fn top_level(ix: &Index, si: usize, out: &mut String) {
    let (own, _) = own_range(ix);
    let tops = |from: usize, to: usize| {
        ix.stmts[from..to]
            .iter()
            .enumerate()
            .filter(|(_, s)| s.func.is_none())
            .map(move |(k, _)| from + k)
    };
    if si < own {
        w!(
            out,
            "outside every function (top level), in the library part: it runs once when the \
             program starts, before the program's own code (from line {})",
            ix.own_from
        );
    } else {
        let nr = tops(own, si + 1).count();
        let all = tops(own, ix.stmts.len()).count();
        w!(
            out,
            "outside every function (top level): it runs once, when the program starts - \
             statement {nr} of the {all} top-level statements of the program's own code \
             (lines {}-{})",
            ix.own_from,
            ix.last_line()
        );
    }
    // Three top-level statements before it and three after it; a function
    // that lies between two of them is named.
    let before: Vec<usize> = {
        let mut v: Vec<usize> = tops(0, si).rev().take(3).collect();
        v.reverse();
        v
    };
    let after: Vec<usize> = tops(si + 1, ix.stmts.len()).take(3).collect();
    w!(out, "the top-level lines round it:");
    let mut last: Option<usize> = None;
    for &i in before.iter().chain(std::iter::once(&si)).chain(&after) {
        if let Some(l) = last
            && i > l + 1
        {
            let first = &ix.stmts[l + 1];
            let n = ix.stmts[l + 1..i]
                .iter()
                .filter(|s| s.func.is_some_and(|f| ix.funcs[f as usize].start == s.line))
                .count();
            let what = match n {
                1 => format!("function {}", ix.func_name_at(first.line)),
                n => format!("{n} functions"),
            };
            w!(
                out,
                "         ... {what}, lines {}-{} ...",
                first.line,
                ix.stmts[i - 1].line
            );
        }
        let s = &ix.stmts[i];
        let mark = if i == si { ">" } else { " " };
        w!(out, " {mark}{:>6}: {}", s.line, clip(&s.text, 120));
        last = Some(i);
    }
}

pub fn at(cx: &Ctx, arg: &str, out: &mut String) {
    let ix = &cx.ix;
    let Ok(line) = arg.trim().parse::<u32>() else {
        w!(out, "at needs a line number, got `{arg}`.");
        return;
    };
    if line == 0 || line > ix.last_line() {
        w!(out, "the original has lines 1-{}.", ix.last_line());
        return;
    }
    let fx = cx.facts();
    let j = Judge { ix, fx };
    let max = cx.max.unwrap_or(40);
    let Some(si) = ix.stmt_at(line) else {
        w!(out, "no statement at or before line {line}.");
        return;
    };
    let st = &ix.stmts[si];
    if st.line != line {
        w!(
            out,
            "line {line} holds no statement; the one before it is {}.",
            st.line
        );
    }
    w!(out, "{}: {}", st.line, clip(&st.text, 130));
    let func = ix.func_at(st.line);
    let (lo, hi) = match func {
        Some(f) => {
            let fu = &ix.funcs[f as usize];
            w!(
                out,
                "in {} {}-{}: Func {}({})",
                fu.name,
                fu.start,
                fu.end,
                fu.name,
                clip(&fu.params, 90)
            );
            ix.body(f)
        }
        None => {
            top_level(ix, si, out);
            own_range(ix)
        }
    };
    match func {
        Some(_) => blocks_around(ix, si, lo, hi, out),
        None => blocks_around(ix, si, 0, ix.stmts.len(), out),
    }
    // How the message comes in.
    let vars = fx.msg_vars(ix, func);
    if vars.is_empty() {
        let who = match func {
            Some(_) => "this function reads no GUI message and gets none handed in",
            None => "the top-level code reads no GUI message",
        };
        w!(out, "message: {who}");
    }
    let r = j.reach(lo, si);
    for &v in &vars {
        for i in (lo..hi).filter(|&i| fx.is_read(i)) {
            let s = &ix.stmts[i];
            let reads_v =
                (0..s.toks.len()).any(|k| s.toks[k].k == K::Var && ix.find_var(s.t(k)) == Some(v));
            if !reads_v {
                continue;
            }
            let mark = if Some(i) == r.read {
                "  <- the read before the line"
            } else {
                ""
            };
            // The loop the read stands in.
            let mut level = 0i32;
            let mut lp = String::new();
            for k in (lo..i).rev() {
                let (opens, _, closes) = block_effect(&ix.stmts[k]);
                if closes {
                    level += 1;
                } else if opens && level > 0 {
                    level -= 1;
                } else if opens && matches!(ix.stmts[k].head().as_str(), "WHILE" | "DO" | "FOR") {
                    lp = format!(
                        "  [in the loop `{}` at {}]",
                        clip(&ix.stmts[k].text, 40),
                        ix.stmts[k].line
                    );
                    break;
                }
            }
            w!(
                out,
                "message: {} read at {}: {}{lp}{mark}",
                var(ix, v),
                s.line,
                clip(&s.text, 80)
            );
            // The argument of GUIGetMsg is its `advanced` flag, not a window.
            if let Some(k) = (0..s.toks.len()).find(|&k| fx.is_getter_at(ix, s, k))
                && closing(s, k + 1).is_some_and(|c| c > k + 2)
                && !(s.is(k + 2, K::Num, "0") || s.is(k + 2, K::Num, "1"))
            {
                w!(
                    out,
                    "         (what stands in the brackets goes to GUIGetMsg as its `advanced` flag)"
                );
            }
        }
    }
    if !vars.is_empty() {
        // The variable the way is about: the one read before the line, or
        // the parameter.
        let msg = r
            .read
            .and_then(|i| {
                let s = &ix.stmts[i];
                vars.iter().copied().find(|&v| {
                    (0..s.toks.len())
                        .any(|k| s.toks[k].k == K::Var && ix.find_var(s.t(k)) == Some(v))
                })
            })
            .or_else(|| {
                vars.iter()
                    .copied()
                    .find(|&v| param_number(fx, ix, func, v).is_some())
            });
        for l in reach_lines(&j, func, msg, &r, max, true) {
            w!(out, "{l}");
        }
    }
    // The blocks around the line, from the outside in.
    let all = blocks(ix, lo, hi);
    let around: Vec<&Block> = all
        .iter()
        .filter(|b| b.open <= si && si <= b.close)
        .collect();
    if around.is_empty() {
        w!(out, "the line stands in no Select or Switch.");
    }
    for b in around {
        let whole = b.open == si;
        let upto = if whole {
            b.cases.len()
        } else {
            b.cases.iter().filter(|c| c.stmt <= si).count()
        };
        let head = if whole {
            "the line opens it; all its cases".to_string()
        } else {
            format!("the line is in case {upto}")
        };
        w!(
            out,
            "--- {} {}-{}, {} cases; {head}",
            block_name(ix, b),
            ix.stmts[b.open].line,
            ix.stmts[b.close].line,
            b.cases.len()
        );
        for (k, c) in b.cases.iter().take(upto).enumerate() {
            let cs = &ix.stmts[c.stmt];
            let v = j.case(b, c);
            let mut note = String::new();
            if v.tri == Tri::True {
                note = if v.dead.is_empty() {
                    "   <- true at message 0".to_string()
                } else {
                    format!("   <- true at message 0: {}", why(ix, fx, &v))
                };
            }
            if c.stmt == si {
                note.push_str("   <- the line");
            } else if k + 1 == upto && !whole {
                note.push_str("   <- holds the line");
            }
            w!(
                out,
                "  {} {:3}  {}{note}",
                cs.line,
                k + 1,
                clip(&cs.text, 120)
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{ctx, lines_in};

    const SAMPLE: &str = r#"Global $BTSAVE, $BTGONE, $BTALSO, $BTZERO = 0
Func BUILD()
$BTSAVE = GUICtrlCreateButton("Save", 1, 1)
EndFunc
Func LOOP()
While 1
$NMSG = GUIGetMsg()
If HELPER($NMSG) Then ContinueLoop
If $X Then Return
Select
Case $NMSG = $BTSAVE
SAVE()
Case $NMSG = $BTGONE
GUICtrlSetState($BTSAVE, 64)
GONE($BTSAVE)
Case $NMSG = $BTALSO
ALSO()
Case $NMSG = $BTSAVE Or $X = 5
Case Else
EndSelect
WEnd
EndFunc
Func HELPER($M)
If $M = $BTSAVE Then Return 1
Switch $M
Case $BTSAVE
Case $BTZERO
GUICtrlSetState($BTSAVE, 64)
EndSwitch
If $M = $BTZERO Then Return 3
EndFunc
Func QUIET()
While 1
$NMSG = GUIGetMsg()
If $NMSG = 0 Then ContinueLoop
Select
Case $NMSG = $BTGONE
Case $NMSG = $BTGONE
GONE(1)
EndSelect
WEnd
EndFunc
"#;

    #[test]
    fn idle_lists_the_first_case_the_handler_and_what_it_starves() {
        let cx = ctx(SAMPLE);
        let mut out = String::new();
        idle(&cx, None, &mut out);
        let want = [
            "3 Select/Switch blocks have a Case",
            "LOOP 5-22  Select 10-20, 5 cases",
            "  13  case 2: Case $NMSG = $BTGONE",
            "         $BTGONE never gets a value",
            "  message 0 gets here unless one of these leaves first (between the read at 7 and here):",
            "    8: If HELPER($NMSG) Then ContinueLoop",
            "    + 1 more that may leave, under a condition without the message",
            "  handler 14-15: 2 lines, 1 of them not plain GUICtrlSet* calls:",
            "    15: GONE($BTSAVE)",
            "  starves at message 0: 1 later cases that are true at message 0 too and so never run (16 $BTALSO); 1 later cases that test something besides the message; Case Else at 19",
            "HELPER 23-31  Switch $M 25-29, 2 cases",
            "  27  case 2: Case $BTZERO",
            "         $BTZERO only ever 0 (1)",
            "  the message is parameter 1 ($M); 1 caller hands it in",
            "    nothing sure stops message 0 before the call in 1: LOOP 8",
            "  inside this function message 0 gets here unless one of these leaves first:",
            "    24: If $M = $BTSAVE Then Return 1",
            "  handler 28: 1 line, a plain GUICtrlSet* call",
            "  starves: nothing - no later Case can be true at message 0",
            "QUIET 32-42  Select 36-40, 2 cases",
            "  message 0 does not get here: a line above it leaves at message 0",
            "    35: If $NMSG = 0 Then ContinueLoop",
            "  handler: empty - nothing runs, and no Case below it is tried",
            "  starves at message 0: 1 later cases that are true at message 0 too and so never run (38 $BTGONE)",
            "1 If lines are true at message 0 for the same reason:",
            "  30  HELPER                 If $M = $BTZERO Then Return 3",
            "         $BTZERO only ever 0 (1); nothing sure stops message 0 before it (1 line may leave first)",
        ];
        for line in want {
            assert!(out.contains(line), "missing `{line}` in:\n{out}");
        }
        // One function only.
        let mut out = String::new();
        idle(&cx, Some("quiet"), &mut out);
        assert!(out.starts_with("1 Select/Switch block has a Case"));
        assert!(!out.contains("HELPER"));
    }

    #[test]
    fn at_shows_the_read_the_way_and_the_cases_before_the_line() {
        let cx = ctx(SAMPLE);
        let mut out = String::new();
        at(&cx, "17", &mut out);
        let want = [
            "17: ALSO()",
            "in LOOP 5-22: Func LOOP()",
            "message: $NMSG read at 7: $NMSG = GUIGetMsg()  [in the loop `While 1` at 6]  <- the read before the line",
            "message 0 does not get here: a Case above it is true at message 0 and takes it",
            "  13: Case $NMSG = $BTGONE",
            "--- Select 10-20, 5 cases; the line is in case 3",
            "  11   1  Case $NMSG = $BTSAVE",
            "  13   2  Case $NMSG = $BTGONE   <- true at message 0: $BTGONE never gets a value",
            "  16   3  Case $NMSG = $BTALSO   <- true at message 0: $BTALSO never gets a value   <- holds the line",
        ];
        for line in want {
            assert!(out.contains(line), "missing `{line}` in:\n{out}");
        }
        assert!(
            !out.contains("  18   4"),
            "cases after the line are not listed"
        );
        // The first true Case itself: message 0 gets to it; every use of the
        // message on the way is listed, those that may leave with a star.
        let mut out = String::new();
        at(&cx, "13", &mut out);
        let want = [
            "message 0 gets here unless a line marked * leaves first (between the read at 7 and here):",
            "  * 8: If HELPER($NMSG) Then ContinueLoop",
            "  + 1 more that may leave, under a condition without the message",
            "  13   2  Case $NMSG = $BTGONE   <- true at message 0: $BTGONE never gets a value   <- the line",
        ];
        for line in want {
            assert!(out.contains(line), "missing `{line}` in:\n{out}");
        }
        assert!(!out.contains("under 11"), "{out}");
        // A function that gets the message as a parameter.
        let mut out = String::new();
        at(&cx, "28", &mut out);
        let want = [
            "the message is parameter 1 ($M); 1 caller hands it in",
            "  nothing sure stops message 0 before the call in 1: LOOP 8",
            "inside this function message 0 gets here unless a line marked * leaves first:",
            "  * 24: If $M = $BTSAVE Then Return 1",
            "  under 27: Case $BTZERO  (true at message 0)",
            "--- Switch $M 25-29, 2 cases; the line is in case 2",
        ];
        for line in want {
            assert!(out.contains(line), "missing `{line}` in:\n{out}");
        }
        // The line that opens a block shows all its cases.
        let mut out = String::new();
        at(&cx, "36", &mut out);
        assert!(out.contains("the line opens it; all its cases"), "{out}");
        assert!(out.contains("  38   2  Case $NMSG = $BTGONE"), "{out}");
        let mut out = String::new();
        at(&cx, "3", &mut out);
        assert!(out.contains("this function reads no GUI message"), "{out}");
        assert!(
            out.contains("the line stands in no Select or Switch."),
            "{out}"
        );
    }

    /// A function without any message, and top-level code round functions.
    const BLOCKS: &str = r#"Func _LIB()
EndFunc
Global $T = 1
Func SAVE($A)
If $A = 1 Then
For $I = 0 To 3
With $OBJ
If $I Then
X($I)
ElseIf $I = 2 Then
Y($I)
Else
Do
Z($I)
Until $I
EndIf
EndWith
Next
EndIf
Switch $A
Case 1
While $A
If $A Then Return
WEnd
EndSwitch
Return 1
EndFunc
If $T Then
$T = 2
EndIf
Func AFTER()
EndFunc
$T = 3
"#;

    #[test]
    fn at_lists_every_block_around_the_line() {
        let cx = ctx(BLOCKS);
        let said = |line: &str| {
            let mut out = String::new();
            at(&cx, line, &mut out);
            out
        };
        // If, For, With, a later branch of an If, Do: outermost first.
        let out = said("14");
        lines_in(
            &out,
            &[
                "14: Z($I)",
                "in SAVE 4-27: Func SAVE($A)",
                "BLOCKS around the line, outermost first (each with its own line; `..` the \
             line that closes it):",
                "5  If $A = 1 Then                                               .. 19",
                "6  For $I = 0 To 3                                              .. 18",
                "7  With $OBJ                                                    .. 17",
                "8  If $I Then                                                   .. 16",
                "12      Else                                                     branch 3 of 3, runs 13-15",
                "13  Do                                                           .. 15",
                "message: this function reads no GUI message and gets none handed in",
            ],
        );
        // The branch line itself, and the line that opens a block.
        let out = said("10");
        assert!(
            out.contains(
                "     10      ElseIf $I = 2 Then                                       branch 2 \
                 of 3, runs 11-11   <- the line"
            ),
            "{out}"
        );
        let out = said("22");
        lines_in(
            &out,
            &[
                "20  Switch $A                                                    .. 25",
                "21      Case 1                                                   case 1 of 1, runs 22-24",
                "22  While $A                                                     .. 24   <- the line: it opens this block",
            ],
        );
        // A line that closes a block, a line under no block, the first line.
        assert!(
            said("18")
                .contains("  the line closes a block; the list is what stands around that block"),
            "{}",
            said("18")
        );
        assert!(
            said("26").contains(
                "BLOCKS around the line: none - it runs whenever the function gets as far as it"
            ),
            "{}",
            said("26")
        );
        assert!(
            said("4")
                .contains("BLOCKS around the line: none - it is the first line of the function"),
            "{}",
            said("4")
        );
        // The top level: where the line stands in the start-up code, the
        // lines round it with the functions between them, and its blocks.
        let out = said("29");
        lines_in(
            &out,
            &[
                "29: $T = 2",
                "outside every function (top level): it runs once, when the program starts - \
             statement 3 of the 5 top-level statements of the program's own code (lines \
             3-33)",
                "the top-level lines round it:",
                "3: Global $T = 1",
                "... function SAVE, lines 4-27 ...",
                "28: If $T Then",
                ">    29: $T = 2",
                "30: EndIf",
                "... function AFTER, lines 31-32 ...",
                "33: $T = 3",
                "BLOCKS around the line, outermost first (each with its own line; `..` the \
             line that closes it):",
                "28  If $T Then                                                   .. 30",
                "message: the top-level code reads no GUI message",
            ],
        );
        assert!(
            said("33").contains(
                "BLOCKS around the line: none - no condition and no loop stands around it"
            ),
            "{}",
            said("33")
        );
    }

    /// The lines the audit named: the blocks inside a Case, a line in no
    /// Select at all, and a line of the start-up code.
    #[test]
    fn blocks_in_the_real_original() {
        let Some(cx) = crate::tests::real() else {
            return;
        };
        let said = |line: &str| {
            let mut out = String::new();
            at(&cx, line, &mut out);
            out
        };
        lines_in(
            &said("69131"),
            &[
                "in CREATEDOCKLANDSGUI 68911-69253: Func CREATEDOCKLANDSGUI()",
                "69071  While 1                                                      .. 69252",
                "69091  Select                                                       .. 69251",
                "69124      Case $NMSG = $GUI_EVENT_PRIMARYUP                        case 2 of 20, runs 69125-69142",
                "69125  If $DRAGOBJ <> + -1 Then                                     .. 69141",
                "69127  If IsArray($ACUR) Then                                       .. 69140",
                "69128  For $Z = 0 To 19                                             .. 69139",
                "69129  If $ACUR[4] = $BTDOCKLANDTRADERGOODS[$Z] Then                .. 69138",
            ],
        );
        lines_in(
            &said("73673"),
            &[
                "73605  While 1                                                      .. 73860",
                "73645  Select                                                       .. 73859",
                "73670      Case $NMSG = $BTCLONESKIN                                case 5 of 38, runs 73671-73693",
                "73673  If $SGUID <> \"\" And $SNAME <> \"\" Then                        .. 73693   <- the line: it opens this block",
            ],
        );
        lines_in(
            &said("73805"),
            &[
                "73801      Case $NMSG = $BTSAVETRADE                                case 34 of 38, runs 73802-73818",
                "73805  If StringLen($MODNAME) Then                                  .. 73818   <- the line: it opens this block",
            ],
        );
        // In no Select: a plain If under the loop.
        lines_in(
            &said("77136"),
            &[
                "77050  While 1                                                      .. 77467",
                "77132  If $IDHITLIST = GUICtrlGetHandle($CONNECTS) Then             .. 77209",
                "77136  If $FROM <> \"\" And $TO <> \"\" Then                            .. 77169   <- the line: it opens this block",
            ],
        );
        // A function that reads no message: the Else branch of an If.
        lines_in(
            &said("36173"),
            &[
                "36161  If $FE And Not $FOVERWRITE Then                              .. 36176",
                "36172      Else                                                     branch 2 of 2, runs 36173-36175",
            ],
        );
        lines_in(
            &said("38234"),
            &[
                "outside every function (top level): it runs once, when the program starts - \
                 statement 47 of the 1487 top-level statements of the program's own code (lines \
                 38141-78572)",
                "the top-level lines round it:",
                "BLOCKS around the line: none - no condition and no loop stands around it",
                "message: the top-level code reads no GUI message",
            ],
        );
    }

    #[test]
    fn plain_control_calls() {
        let ix = Index::parse(
            "GUICtrlSetState($A, 64)\nGUICtrlSetData($A, F(1))\nX(GUICtrlSetState($A, 1))\nGUICtrlSetState($A, 1) + 1\n",
        );
        let got: Vec<bool> = ix.stmts.iter().map(plain_set).collect();
        assert_eq!(got, [true, true, false, false]);
    }
}
