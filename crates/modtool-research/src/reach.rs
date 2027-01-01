//! Which functions of the original can run at all.
//!
//! A function can run when a way leads to it from the top-level code (the
//! lines outside every function): a call, the bare name used as a value, or
//! a name in a text at a place where a function is taken (see `takes`).
//! "Has a caller" is not "can run": a function that is called only by
//! functions nothing calls is as dead as they are.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fmt::Write;

use crate::au3::{CallKind, CallSite, Index, K, Stmt};
use crate::cmd::{builtin_calls, count, evidence, lines_list, more, need_func};
use crate::cond::{self, How, Lit, Never, Ruled};
use crate::expr::{Arms, DECLARED, GlobalValue, World};
use crate::flow::Facts;
use crate::takes::{NAMERS, TAKERS, only_names};
use crate::{Ctx, clip};

/// What a global holds wherever it is read, when that is sure: "" (no line
/// gives it a value), the number of an Enum member, or the literal it is
/// declared with at the top level when no line writes it again. The tokens
/// `[x, y)` must be the variable alone.
pub fn constant(world: &World, st: &Stmt, x: usize, y: usize) -> Option<Lit> {
    let ix = world.ix;
    if x + 1 != y || st.toks[x].k != K::Var {
        return None;
    }
    let var = ix.find_var(st.t(x))?;
    if !ix.globals.contains(&var) || ix.is_local_at(st.func, var, st.line) {
        return None;
    }
    match &*world.global_value(var) {
        GlobalValue::Never => Some(Lit::Text(String::new())),
        GlobalValue::Number(n) => n.parse().ok().map(Lit::Num),
        GlobalValue::Is {
            stmt,
            from,
            to,
            how,
        } if *how == DECLARED && ix.stmts[*stmt].func.is_none() => {
            cond::literal(&ix.stmts[*stmt], *from, *to)
        }
        _ => None,
    }
}

/// The globals of a statement that hold one value only, in words:
/// "$G_X is 0 (declared 39614, no line writes it again)".
fn constants_of(world: &World, st: &Stmt) -> Vec<String> {
    let ix = world.ix;
    let mut out: Vec<String> = Vec::new();
    for i in 0..st.toks.len() {
        let Some(lit) = constant(world, st, i, i + 1) else {
            continue;
        };
        if st.is_op(i + 1, ".") || st.is_op(i + 1, "[") || st.is_op(i + 1, "(") {
            continue;
        }
        let Some(var) = ix.find_var(st.t(i)) else {
            continue;
        };
        let name = format!("${}", ix.var_names[var as usize]);
        let s = match &*world.global_value(var) {
            GlobalValue::Never => format!("{name} never gets a value: it holds \"\""),
            GlobalValue::Number(n) => format!("{name} is the Enum member {n}"),
            GlobalValue::Is { stmt, .. } => format!(
                "{name} is {} (declared {}, no line writes it again)",
                lit.show(),
                ix.stmts[*stmt].line
            ),
            GlobalValue::Open => continue,
        };
        if !out.contains(&s) {
            out.push(s);
        }
    }
    out
}

/// The ways into every function, and the functions no way leads to.
pub struct Reach {
    /// For every function the place (its number in `ix.calls`) it is first
    /// reached through on a shortest way from the top-level code. None: no
    /// way leads to it.
    pub by: Vec<Option<u32>>,
    /// The number of steps of that way.
    pub depth: Vec<u32>,
    /// For every function the functions it can run through (not itself),
    /// each with the lines; None is the top-level code.
    pub callers: Vec<Vec<(Option<u32>, Vec<u32>)>>,
    /// The functions that call themselves.
    pub own_call: Vec<bool>,
    /// The places a function can run through, by the function they stand
    /// in; the last list is the top-level code.
    outs: Vec<Vec<u32>>,
}

/// The same with the places left out that never run.
pub struct Strict {
    /// The places that never run: a condition around them is decided by
    /// globals that only ever hold one value.
    pub never: HashMap<u32, Never>,
    /// For every function: reached also without those places.
    pub live: Vec<bool>,
}

impl Reach {
    pub fn new(ix: &Index) -> Reach {
        let n = ix.funcs.len();
        let mut outs: Vec<Vec<u32>> = vec![Vec::new(); n + 1];
        let mut callers: Vec<Vec<(Option<u32>, Vec<u32>)>> = vec![Vec::new(); n];
        let mut own_call = vec![false; n];
        for (k, c) in ix.calls.iter().enumerate() {
            if !c.runs() {
                continue;
            }
            outs[c.caller.map_or(n, |f| f as usize)].push(k as u32);
            if c.caller == Some(c.callee) {
                own_call[c.callee as usize] = true;
                continue;
            }
            let list = &mut callers[c.callee as usize];
            match list.iter_mut().find(|e| e.0 == c.caller) {
                Some(e) => e.1.push(c.line),
                None => list.push((c.caller, vec![c.line])),
            }
        }
        let mut r = Reach {
            by: Vec::new(),
            depth: Vec::new(),
            callers,
            own_call,
            outs,
        };
        (r.by, r.depth) = r.walk(ix, &|_| false);
        r
    }

    /// From the top-level code along every place that `skip` leaves in:
    /// for each function the place it is first reached through, and the
    /// number of steps.
    fn walk(&self, ix: &Index, skip: &dyn Fn(u32) -> bool) -> (Vec<Option<u32>>, Vec<u32>) {
        let n = ix.funcs.len();
        let mut by: Vec<Option<u32>> = vec![None; n];
        let mut depth = vec![0u32; n];
        let mut queue: VecDeque<(usize, u32)> = VecDeque::new();
        queue.push_back((n, 0));
        while let Some((from, d)) = queue.pop_front() {
            for &k in &self.outs[from] {
                let g = ix.calls[k as usize].callee as usize;
                if by[g].is_some() || skip(k) {
                    continue;
                }
                by[g] = Some(k);
                depth[g] = d + 1;
                queue.push_back((g, d + 1));
            }
        }
        (by, depth)
    }

    /// The places in reachable code that never run, and what is reached
    /// without them.
    pub fn strict(&self, ix: &Index, fx: &Facts) -> Strict {
        let n = ix.funcs.len();
        let (by, outs) = (&self.by, &self.outs);
        let world = World::new(ix, fx);
        let known = |si: usize, x: usize, y: usize| constant(&world, &ix.stmts[si], x, y);
        let mut never: HashMap<u32, Never> = HashMap::new();
        for (from, sites) in outs.iter().enumerate().take(n) {
            if sites.is_empty() || by[from].is_none() {
                continue;
            }
            let scope = world.scope(Some(from as u32));
            let ruled = Ruled::new(ix, &scope.arms, scope.a, scope.b, &known);
            for &k in sites {
                let c = &ix.calls[k as usize];
                if c.at.0 != u32::MAX
                    && let Some(nv) = ruled.never_runs(c.at.0 as usize, c.at.1 as usize)
                {
                    never.insert(k, nv);
                }
            }
        }
        // The top-level code stands between the functions; each stretch of
        // it is judged on its own. A line of it that always leaves, in no
        // block, ends the program: no top-level line after it runs.
        let mut ended: Option<usize> = None;
        let mut next = 0;
        let mut a = 0;
        while a < ix.stmts.len() {
            if ix.stmts[a].func.is_some() {
                a += 1;
                continue;
            }
            let mut b = a;
            while b < ix.stmts.len() && ix.stmts[b].func.is_none() {
                b += 1;
            }
            let arms = Arms::new(ix, a, b);
            let ruled = Ruled::new(ix, &arms, a, b, &known);
            while next < outs[n].len() {
                let k = outs[n][next];
                let c = &ix.calls[k as usize];
                let si = c.at.0 as usize;
                if c.at.0 != u32::MAX && si >= b {
                    break;
                }
                next += 1;
                if c.at.0 == u32::MAX {
                    continue;
                }
                let found = match ended {
                    Some(stmt) => Some(Never {
                        stmt,
                        how: How::Leaves,
                    }),
                    None => ruled.never_runs(si, c.at.1 as usize),
                };
                if let Some(nv) = found {
                    never.insert(k, nv);
                }
            }
            if ended.is_none() {
                ended = ruled.leaving.iter().copied().find(|&l| arms.of(l) == 0);
            }
            a = b;
        }
        let live = if never.is_empty() {
            by.iter().map(Option::is_some).collect()
        } else {
            let (s, _) = self.walk(ix, &|k| never.contains_key(&k));
            s.iter().map(Option::is_some).collect()
        };
        Strict { never, live }
    }

    pub fn live(&self, f: u32) -> bool {
        self.by[f as usize].is_some()
    }

    /// The places of one shortest way from the top-level code to `f`.
    fn way(&self, ix: &Index, f: u32) -> Vec<u32> {
        let mut out = Vec::new();
        let mut cur = Some(f);
        while let Some(g) = cur {
            let Some(k) = self.by[g as usize] else {
                break;
            };
            out.push(k);
            cur = ix.calls[k as usize].caller;
            if out.len() > ix.funcs.len() {
                break;
            }
        }
        out.reverse();
        out
    }

    /// Why no way leads to a dead function: "called only from X (12),
    /// which nothing calls".
    pub fn why_dead(&self, ix: &Index, f: u32) -> String {
        let name = |g: &Option<u32>| match g {
            Some(g) => ix.funcs[*g as usize].name.as_str(),
            None => "<top level>",
        };
        let mut seen = vec![f];
        let mut s = String::new();
        let mut cur = f;
        loop {
            let first = cur == f;
            let lead = if first { "" } else { "which is " };
            let cs = &self.callers[cur as usize];
            match cs.as_slice() {
                [] => {
                    s += match (first, self.own_call[cur as usize]) {
                        (true, false) => "nothing calls it",
                        (true, true) => "only itself calls it",
                        (false, false) => "which nothing calls",
                        (false, true) => "which only itself calls",
                    };
                    return s;
                }
                [(g, lines)] => {
                    let _ = write!(
                        s,
                        "{lead}called only from {} ({})",
                        name(g),
                        lines_list(lines, 3)
                    );
                    let Some(g) = *g else {
                        return s;
                    };
                    if seen.contains(&g) {
                        s += ": a ring that nothing else calls";
                        return s;
                    }
                    if seen.len() >= 6 {
                        s += " ...";
                        return s;
                    }
                    seen.push(g);
                    s += ", ";
                    cur = g;
                }
                many => {
                    let list: Vec<String> = many
                        .iter()
                        .take(4)
                        .map(|(g, lines)| format!("{} ({})", name(g), lines_list(lines, 2)))
                        .collect();
                    let _ = write!(
                        s,
                        "{lead}called only from dead functions: {}",
                        list.join(", ")
                    );
                    if many.len() > 4 {
                        let _ = write!(s, " +{} more", many.len() - 4);
                    }
                    return s;
                }
            }
        }
    }
}

/// What `reach` is asked for.
#[derive(Default)]
pub struct Opts {
    pub dead: bool,
    pub takers: bool,
    pub never: bool,
}

/// How a place names the function, when it is no plain call.
fn how_named(ix: &Index, c: &CallSite) -> String {
    match c.kind {
        CallKind::Call => String::new(),
        CallKind::ByRef => "the bare name, used as a value".to_string(),
        CallKind::ByName => match ix.taking.get(&c.at) {
            Some(why) => format!("by name: {why}"),
            None if only_names(&c.via) => format!("named, not run: {} does not run it", c.via),
            None => format!("by name: handed to {}, which runs it", c.via),
        },
        CallKind::ByNameMaybe => "a text that equals the name".to_string(),
    }
}

/// What a text that only equals a name is handed to.
fn text_stands_in(ix: &Index, c: &CallSite) -> String {
    if c.via.is_empty() {
        return "in no call".to_string();
    }
    if TAKERS.iter().any(|t| c.via.eq_ignore_ascii_case(t.0)) {
        return format!("in {}, not as its function", c.via);
    }
    match ix.find_func(&c.via) {
        Some(_) => format!("handed to {}: no line there runs what it is handed", c.via),
        None => format!("handed to {}, which takes no function", c.via),
    }
}

/// The line that rules a place out, in words.
fn never_words(world: &World, nv: &Never) -> String {
    let st = &world.ix.stmts[nv.stmt];
    let what = match nv.how {
        How::False => "is never true",
        How::Taken => "is always true, so the later branches of its block never run",
        How::Leaves => "always leaves first",
    };
    let consts = constants_of(world, st);
    let tail = if consts.is_empty() {
        String::new()
    } else {
        format!(" - {}", consts.join("; "))
    };
    format!("line {} {what}: `{}`{tail}", st.line, clip(&st.text, 90))
}

/// The texts that only equal the name of a dead function: listed, so that
/// a reader can judge them.
fn doubtful(cx: &Ctx, r: &Reach, out: &mut String) {
    let ix = &cx.ix;
    let sites: Vec<&CallSite> = ix
        .calls
        .iter()
        .filter(|c| c.kind == CallKind::ByNameMaybe && !r.live(c.callee))
        .collect();
    let (own, lib): (Vec<&CallSite>, Vec<&CallSite>) =
        sites.iter().partition(|c| ix.is_own(c.callee));
    w!(
        out,
        "TEXTS THAT EQUAL THE NAME OF A DEAD FUNCTION: {} for own functions, {} for library \
         functions",
        count(own.len(), "place"),
        lib.len()
    );
    w!(
        out,
        "(not counted as a way: nothing takes a function there. Listed to be judged by a reader.)"
    );
    for c in &own {
        w!(
            out,
            "  {:5}  {:<24} in {:<24} {}   [{}]",
            c.line,
            ix.funcs[c.callee as usize].name,
            ix.func_name_at(c.line),
            clip(&ix.lines[c.line as usize], 80),
            text_stands_in(ix, c)
        );
    }
    if !lib.is_empty() {
        // By what the text is handed to: most are error texts of a library.
        let mut by: BTreeMap<String, (usize, Vec<&str>)> = BTreeMap::new();
        for c in &lib {
            let e = by.entry(text_stands_in(ix, c)).or_default();
            e.0 += 1;
            let name = ix.funcs[c.callee as usize].name.as_str();
            if !e.1.contains(&name) {
                e.1.push(name);
            }
        }
        for (what, (n, names)) in &by {
            w!(
                out,
                "  library: {n} {what}, naming {}: {}",
                count(names.len(), "dead function"),
                clip(&names.join(" "), 110)
            );
        }
    }
}

/// The places where a function is taken and its name is not in the text.
fn unread(cx: &Ctx, out: &mut String) {
    let ix = &cx.ix;
    if ix.unread.is_empty() {
        return;
    }
    w!(
        out,
        "NAMES THAT ARE NOT IN THE TEXT: {} (UNSURE: what runs through them cannot be read)",
        count(ix.unread.len(), "place")
    );
    for u in &ix.unread {
        w!(
            out,
            "  {:5}  {:<24} {}",
            u.line,
            ix.func_name_at(u.line),
            clip(&ix.lines[u.line as usize], 90)
        );
        w!(out, "         {}", u.what);
    }
}

/// The functions that every way to runs through a place that never runs.
fn behind_never(cx: &Ctx, r: &Reach, out: &mut String) {
    let ix = &cx.ix;
    let strict = cx.strict();
    let world = World::new(ix, cx.facts());
    let only: Vec<u32> = (0..ix.funcs.len() as u32)
        .filter(|&f| r.live(f) && !strict.live[f as usize])
        .collect();
    let own = only.iter().filter(|&&f| ix.is_own(f)).count();
    w!(
        out,
        "REACHABLE ONLY BEHIND A CONDITION THAT IS NEVER TRUE: {}",
        if only.is_empty() {
            "none".to_string()
        } else {
            format!(
                "{} ({own} own, {} library)",
                count(only.len(), "function"),
                only.len() - own
            )
        }
    );
    for &f in &only {
        let func = &ix.funcs[f as usize];
        // The places that name it from code that does run.
        let direct: Vec<(u32, &CallSite)> = ix
            .calls
            .iter()
            .enumerate()
            .filter(|(_, c)| {
                c.callee == f
                    && c.runs()
                    && c.caller != Some(f)
                    && c.caller.is_none_or(|g| strict.live[g as usize])
            })
            .map(|(k, c)| (k as u32, c))
            .collect();
        if direct.is_empty() {
            let through: Vec<&str> = r.callers[f as usize]
                .iter()
                .filter_map(|(g, _)| *g)
                .filter(|&g| r.live(g))
                .map(|g| ix.funcs[g as usize].name.as_str())
                .collect();
            w!(
                out,
                "  {} ({}-{}): reached only through {}",
                func.name,
                func.start,
                func.end,
                through.join(", ")
            );
            continue;
        }
        w!(
            out,
            "  {} ({}-{}): {} it from code that runs, and none of them runs:",
            func.name,
            func.start,
            func.end,
            if direct.len() == 1 {
                "1 place names".to_string()
            } else {
                format!("{} places name", direct.len())
            }
        );
        for (k, c) in &direct {
            if let Some(nv) = strict.never.get(k) {
                w!(
                    out,
                    "    {:5} in {}: {}",
                    c.line,
                    ix.func_name_at(c.line),
                    never_words(&world, nv)
                );
            }
        }
    }
    let n = strict.never.len();
    if n > 0 {
        w!(
            out,
            "  ({} in reachable code never {} for such a reason; `reach --never` lists them.)",
            count(n, "call"),
            if n == 1 { "runs" } else { "run" }
        );
    }
}

/// `reach --never`: every place in reachable code that names a function
/// and never runs.
fn never_list(cx: &Ctx, out: &mut String) {
    let ix = &cx.ix;
    let world = World::new(ix, cx.facts());
    let mut list: Vec<(&CallSite, &Never)> = cx
        .strict()
        .never
        .iter()
        .map(|(k, nv)| (&ix.calls[*k as usize], nv))
        .collect();
    list.sort_by_key(|(c, _)| (c.line, c.at.1));
    let own = list.iter().filter(|(c, _)| c.line >= ix.own_from).count();
    w!(
        out,
        "CALLS THAT NEVER RUN: {} in reachable code ({own} in own code, {} in library code)",
        list.len(),
        list.len() - own
    );
    w!(
        out,
        "A condition around the call is decided by globals that only ever hold one value: the \
         value they are declared with at the top level when no line writes them again, an Enum \
         member, or \"\" when no line gives them a value. Grouped by the line that decides."
    );
    let mut groups: Vec<(usize, How, Vec<&CallSite>)> = Vec::new();
    for (c, nv) in &list {
        match groups.iter_mut().find(|g| g.0 == nv.stmt && g.1 == nv.how) {
            Some(g) => g.2.push(c),
            None => groups.push((nv.stmt, nv.how, vec![c])),
        }
    }
    groups.sort_by_key(|g| g.0);
    let max = cx.max.unwrap_or(200);
    let own_only: Vec<&(usize, How, Vec<&CallSite>)> = groups
        .iter()
        .filter(|g| ix.stmts[g.0].line >= ix.own_from)
        .collect();
    for (stmt, how, calls) in own_only.iter().take(max).map(|g| (g.0, g.1, &g.2)) {
        let st = &ix.stmts[stmt];
        w!(
            out,
            "{} in {}",
            never_words(&world, &Never { stmt, how }),
            ix.func_name_at(st.line)
        );
        let mut names: Vec<String> = Vec::new();
        for c in calls.iter() {
            let s = format!("{} ({})", ix.funcs[c.callee as usize].name, c.line);
            if !names.contains(&s) {
                names.push(s);
            }
        }
        w!(out, "    never runs: {}", clip(&names.join(", "), 150));
    }
    more(out, max.min(own_only.len()), own_only.len());
    let lib = groups.len() - own_only.len();
    if lib > 0 {
        w!(
            out,
            "library code: {} more, not listed",
            count(lib, "deciding line")
        );
    }
}

/// `reach --takers`: what takes a function.
fn takers(cx: &Ctx, out: &mut String) {
    let ix = &cx.ix;
    let names: Vec<String> = TAKERS.iter().map(|t| t.0.to_string()).collect();
    let places = builtin_calls(ix, &names);
    w!(
        out,
        "BUILT-INS that run the function they are handed, and how often the file calls them:"
    );
    let nth = ["1st", "2nd", "3rd"];
    for ((name, pos), sites) in TAKERS.iter().zip(&places) {
        w!(
            out,
            "  {:<28} the {} argument   {}",
            name,
            nth[*pos],
            count(sites.len(), "place")
        );
    }
    w!(out, "  #OnAutoItStartRegister       the name after it");
    let names: Vec<String> = NAMERS.iter().map(|t| t.to_string()).collect();
    let places = builtin_calls(ix, &names);
    w!(
        out,
        "BUILT-INS that are handed a function and do not run it (no way into it):"
    );
    for (name, sites) in NAMERS.iter().zip(&places) {
        w!(out, "  {:<28} {}", name, count(sites.len(), "place"));
    }
    let params = ix.takers.iter().filter(|t| t.param.is_some()).count();
    w!(
        out,
        "VARIABLES OF THE FILE that take a function: {} ({params} of them parameters). A text \
         handed or given to one of them is a call by name.",
        ix.takers.len()
    );
    for t in &ix.takers {
        let whose = match (t.func, t.param) {
            (Some(f), Some(p)) => format!("{} parameter {}", ix.funcs[f as usize].name, p + 1),
            (Some(f), None) => format!("{} local", ix.funcs[f as usize].name),
            (None, _) => "global".to_string(),
        };
        w!(out, "  {:<28} {:<40} {}", t.var, whose, t.why);
    }
    w!(
        out,
        "A variable takes a function when a line hands it to one of the built-ins above, calls it \
         (`$V(..)`), asks IsFunc or FuncName about it (weaker: the line only tests it), or hands \
         it on to such a parameter."
    );
    unread(cx, out);
}

/// The summary: counts, what counts as a way, and what is doubtful.
fn summary(cx: &Ctx, out: &mut String) {
    let ix = &cx.ix;
    let r = cx.reach();
    let n = ix.funcs.len() as u32;
    let own: Vec<u32> = (0..n).filter(|&f| ix.is_own(f)).collect();
    let own_dead: Vec<u32> = own.iter().copied().filter(|&f| !r.live(f)).collect();
    let dead_lines: u32 = own_dead.iter().map(|&f| ix.funcs[f as usize].len()).sum();
    let roots = own_dead
        .iter()
        .filter(|&&f| r.callers[f as usize].is_empty())
        .count();
    let lib = n as usize - own.len();
    let lib_live = (0..n).filter(|&f| !ix.is_own(f) && r.live(f)).count();
    w!(
        out,
        "REACH: the functions of the original that can run. A function is reachable when a way \
         leads to it from the top-level code (the lines outside every function). \"Has a caller\" \
         is not enough: the caller must be reachable too."
    );
    w!(
        out,
        "own functions (from line {}): {}   reachable {}   dead {} ({dead_lines} lines)",
        ix.own_from,
        own.len(),
        own.len() - own_dead.len(),
        own_dead.len()
    );
    w!(
        out,
        "  of the dead: {roots} that nothing calls, {} that only dead functions call   (`reach \
         --dead` lists them with the reason)",
        own_dead.len() - roots
    );
    w!(
        out,
        "library functions: {lib}   reachable {lib_live}   dead {}",
        lib - lib_live
    );
    // What counts.
    let mut kinds = [0usize; 4];
    let mut named_not_run = 0;
    let mut by_builtin: BTreeMap<&str, usize> = BTreeMap::new();
    let mut by_file = 0;
    for c in &ix.calls {
        match c.kind {
            CallKind::Call => kinds[0] += 1,
            CallKind::ByRef => kinds[1] += 1,
            CallKind::ByName if !c.runs() => named_not_run += 1,
            CallKind::ByName => {
                kinds[2] += 1;
                if ix.taking.contains_key(&c.at) {
                    by_file += 1;
                } else {
                    *by_builtin.entry(c.via.as_str()).or_default() += 1;
                }
            }
            CallKind::ByNameMaybe => kinds[3] += 1,
        }
    }
    w!(out, "A WAY IS");
    w!(out, "  {:>6}  a call `NAME(`", kinds[0]);
    w!(
        out,
        "  {:>6}  the bare name of a function used as a value",
        kinds[1]
    );
    let list: Vec<String> = by_builtin
        .iter()
        .map(|(name, n)| format!("{name} {n}"))
        .collect();
    w!(
        out,
        "  {:>6}  a name in a text where a function is taken: by a built-in that runs it ({}), or \
         by a parameter or variable of the file that ends in one ({by_file}). `reach --takers` \
         lists what takes a function.",
        kinds[2],
        list.join(", ")
    );
    w!(out, "NOT A WAY");
    w!(
        out,
        "  {:>6}  a text that only equals a name (`callers` marks it \"by name?\")",
        kinds[3]
    );
    w!(
        out,
        "  {:>6}  a name handed to {}: they do not run it",
        named_not_run,
        NAMERS.join(", ")
    );
    behind_never(cx, r, out);
    doubtful(cx, r, out);
    unread(cx, out);
}

/// `reach --dead`: the dead functions of the program's own code.
fn dead_list(cx: &Ctx, out: &mut String) {
    let ix = &cx.ix;
    let r = cx.reach();
    let n = ix.funcs.len() as u32;
    let dead: Vec<u32> = (0..n).filter(|&f| ix.is_own(f) && !r.live(f)).collect();
    let own = (0..n).filter(|&f| ix.is_own(f)).count();
    let lines: u32 = dead.iter().map(|&f| ix.funcs[f as usize].len()).sum();
    w!(
        out,
        "DEAD: {} of the {own} own functions ({lines} lines). No way leads to them from the \
         top-level code.",
        dead.len()
    );
    // What the port says about their lines, when the port is there.
    let ev = cx.root.is_some().then(|| evidence(cx, false));
    let cited_of = |f: u32| -> Option<u32> {
        let func = &ix.funcs[f as usize];
        ev.as_ref()
            .map(|ev| (func.start..=func.end).filter(|l| ev.cited(*l)).count() as u32)
    };
    if ev.is_some() {
        w!(
            out,
            "cited = lines of it the port points at (a comment or a table row gives the number): \
             the port may carry code there for something that never ran."
        );
        w!(
            out,
            "{:<11}  {:>5} {:>5}  {:<28} why",
            "range",
            "lines",
            "cited",
            "name"
        );
    } else {
        w!(out, "{:<11}  {:>5}  {:<28} why", "range", "lines", "name");
    }
    let max = cx.max.unwrap_or(dead.len());
    let (mut with_cites, mut cited_lines) = (0, 0);
    for (i, &f) in dead.iter().enumerate() {
        let func = &ix.funcs[f as usize];
        let cited = cited_of(f);
        if let Some(c) = cited
            && c > 0
        {
            with_cites += 1;
            cited_lines += c;
        }
        if i >= max {
            continue;
        }
        let mut why = r.why_dead(ix, f);
        // Named by something that does not run it.
        let named: Vec<String> = ix
            .calls
            .iter()
            .filter(|c| c.callee == f && c.kind == CallKind::ByName && !c.runs())
            .map(|c| format!("{} by {}", c.line, c.via))
            .collect();
        if !named.is_empty() {
            let _ = write!(why, "; named, not run: {}", named.join(", "));
        }
        let texts = ix
            .calls
            .iter()
            .filter(|c| c.callee == f && c.kind == CallKind::ByNameMaybe)
            .count();
        if texts > 0 {
            let _ = write!(why, "; {} below", count(texts, "text"));
        }
        let cited = cited.map_or(String::new(), |c| format!(" {c:>5}"));
        w!(
            out,
            "{:>5}-{:<5}  {:>5}{cited}  {:<28} {why}",
            func.start,
            func.end,
            func.len(),
            func.name
        );
    }
    more(out, max.min(dead.len()), dead.len());
    if ev.is_some() {
        w!(
            out,
            "{with_cites} of them have lines the port cites ({cited_lines} lines in all)."
        );
    }
    let lib_dead = (0..n).filter(|&f| !ix.is_own(f) && !r.live(f)).count();
    w!(
        out,
        "library functions: {lib_dead} of {} are dead too, not listed (`reach NAME` says it for \
         one).",
        n as usize - own
    );
    doubtful(cx, r, out);
}

/// `reach NAME`: one shortest way to a function, or why there is none.
fn one(cx: &Ctx, name: &str, out: &mut String) {
    let ix = &cx.ix;
    let Some((f, func)) = need_func(cx, name, out) else {
        return;
    };
    let r = cx.reach();
    let head = format!(
        "{} ({}-{}, {})",
        func.name,
        func.start,
        func.end,
        count(func.len() as usize, "line")
    );
    let notes = |out: &mut String| {
        for c in ix.calls.iter().filter(|c| c.callee == f) {
            let what = match c.kind {
                CallKind::ByNameMaybe => text_stands_in(ix, c),
                CallKind::ByName if !c.runs() => format!("{} does not run it", c.via),
                _ => continue,
            };
            w!(
                out,
                "  not counted: {} in {}: `{}` - the text equals the name; {what}",
                c.line,
                ix.func_name_at(c.line),
                clip(&ix.lines[c.line as usize], 80)
            );
        }
    };
    if !r.live(f) {
        w!(out, "{head}: DEAD - {}", r.why_dead(ix, f));
        for (g, lines) in &r.callers[f as usize] {
            let Some(g) = *g else {
                continue;
            };
            w!(
                out,
                "  {:<28} calls it at {}; it is dead: {}",
                ix.funcs[g as usize].name,
                lines_list(lines, 8),
                r.why_dead(ix, g)
            );
        }
        notes(out);
        return;
    }
    let way = r.way(ix, f);
    w!(
        out,
        "{head}: reachable, {} from the top-level code",
        count(way.len(), "step")
    );
    let mut chain = String::from("  top");
    for &k in &way {
        let c = &ix.calls[k as usize];
        let _ = write!(
            chain,
            " -> {} ({})",
            ix.funcs[c.callee as usize].name, c.line
        );
    }
    w!(out, "{chain}");
    for &k in &way {
        let c = &ix.calls[k as usize];
        let how = how_named(ix, c);
        w!(
            out,
            "  {:5}  {:<28} {}{}",
            c.line,
            ix.func_name_at(c.line),
            clip(&ix.lines[c.line as usize], 90),
            if how.is_empty() {
                String::new()
            } else {
                format!("   [{how}]")
            }
        );
    }
    let places = ix
        .calls
        .iter()
        .filter(|c| c.callee == f && c.runs() && c.caller != Some(f))
        .count();
    let from_live = ix
        .calls
        .iter()
        .filter(|c| {
            c.callee == f && c.runs() && c.caller != Some(f) && c.caller.is_none_or(|g| r.live(g))
        })
        .count();
    w!(
        out,
        "  one shortest way. {} it in all, {from_live} of them in reachable code (`callers {}`).",
        if places == 1 {
            "1 place names".to_string()
        } else {
            format!("{places} places name")
        },
        func.name
    );
    let strict = cx.strict();
    if !strict.live[f as usize] {
        let world = World::new(ix, cx.facts());
        w!(
            out,
            "  BUT every way to it runs through a place that never runs:"
        );
        for &k in &way {
            if let Some(nv) = strict.never.get(&k) {
                let c = &ix.calls[k as usize];
                w!(
                    out,
                    "    {:5} in {}: {}",
                    c.line,
                    ix.func_name_at(c.line),
                    never_words(&world, nv)
                );
            }
        }
    }
    notes(out);
}

pub fn reach(cx: &Ctx, name: Option<&str>, opts: &Opts, out: &mut String) {
    if let Some(name) = name {
        one(cx, name, out);
    } else if opts.dead {
        dead_list(cx, out);
    } else if opts.takers {
        takers(cx, out);
    } else if opts.never {
        never_list(cx, out);
    } else {
        summary(cx, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{ctx, lines_in, real};

    const SAMPLE: &str = "\
Global $G_OFF = 0
Global $G_ON = 1
HotKeySet(\"^k\", KEYPROC)
START(\"MAINLOOP\")
Func START($EP)
Call($EP)
EndFunc
Func MAINLOOP()
A()
If $G_OFF = 1 Then ONLYOFF()
If $G_ON = 1 Then
B()
Else
ELSEONLY()
EndIf
DirRemove($TMP & \"splitmods\", 1)
AdlibUnRegister(\"TOCK\")
EndFunc
Func KEYPROC()
EndFunc
Func A()
A()
EndFunc
Func B()
EndFunc
Func ONLYOFF()
DEEPER()
EndFunc
Func DEEPER()
EndFunc
Func ELSEONLY()
EndFunc
Func SPLITMODS()
DirRemove($TMP & \"splitmods\", 1)
HELPER()
EndFunc
Func HELPER()
LEAF()
EndFunc
Func LEAF()
EndFunc
Func TOCK()
EndFunc
Func RING1()
RING2()
EndFunc
Func RING2()
RING1()
EndFunc
Func LONELY()
LONELY()
EndFunc
Func MANY()
EndFunc
Func USER1()
MANY()
EndFunc
Func USER2()
MANY()
EndFunc
";

    fn said(cx: &Ctx, name: Option<&str>, opts: Opts) -> String {
        let mut out = String::new();
        reach(cx, name, &opts, &mut out);
        out
    }

    #[test]
    fn a_caller_is_not_enough() {
        let cx = ctx(SAMPLE);
        let out = said(&cx, None, Opts::default());
        lines_in(
            &out,
            &[
                "own functions (from line 1): 18   reachable 8   dead 10 (28 lines)",
                "of the dead: 5 that nothing calls, 5 that only dead functions call   (`reach \
                 --dead` lists them with the reason)",
                "14  a call `NAME(`",
                "0  the bare name of a function used as a value",
                // KEYPROC in HotKeySet, MAINLOOP handed to START.
                "2  a name in a text where a function is taken: by a built-in that runs it \
                 (HotKeySet 1), or by a parameter or variable of the file that ends in one (1). \
                 `reach --takers` lists what takes a function.",
                "2  a text that only equals a name (`callers` marks it \"by name?\")",
                "1  a name handed to AdlibUnRegister, OnAutoItExitUnRegister, IsFunc, FuncName: \
                 they do not run it",
                "REACHABLE ONLY BEHIND A CONDITION THAT IS NEVER TRUE: 3 functions (3 own, 0 \
                 library)",
                "ONLYOFF (26-28): 1 place names it from code that runs, and none of them runs:",
                "10 in MAINLOOP: line 10 is never true: `If $G_OFF = 1 Then ONLYOFF()` - $G_OFF \
                 is 0 (declared 1, no line writes it again)",
                "DEEPER (29-30): reached only through ONLYOFF",
                "ELSEONLY (31-32): 1 place names it from code that runs, and none of them runs:",
                "14 in MAINLOOP: line 11 is always true, so the later branches of its block \
                 never run: `If $G_ON = 1 Then` - $G_ON is 1 (declared 2, no line writes it \
                 again)",
                "(2 calls in reachable code never run for such a reason; `reach --never` lists \
                 them.)",
                "TEXTS THAT EQUAL THE NAME OF A DEAD FUNCTION: 2 places for own functions, 0 for \
                 library functions",
                "16  SPLITMODS                in MAINLOOP                 DirRemove($TMP & \
                 \"splitmods\", 1)   [handed to DirRemove, which takes no function]",
                "34  SPLITMODS                in SPLITMODS                DirRemove($TMP & \
                 \"splitmods\", 1)   [handed to DirRemove, which takes no function]",
            ],
        );
        let out = said(
            &cx,
            None,
            Opts {
                dead: true,
                ..Opts::default()
            },
        );
        lines_in(
            &out,
            &[
                "DEAD: 10 of the 18 own functions (28 lines). No way leads to them from the \
                 top-level code.",
                "range        lines  name                         why",
                "33-36         4  SPLITMODS                    nothing calls it; 2 texts below",
                "37-39         3  HELPER                       called only from SPLITMODS (35), \
                 which nothing calls",
                "40-41         2  LEAF                         called only from HELPER (38), which \
                 is called only from SPLITMODS (35), which nothing calls",
                "42-43         2  TOCK                         nothing calls it; named, not run: \
                 17 by AdlibUnRegister",
                "44-46         3  RING1                        called only from RING2 (48), which \
                 is called only from RING1 (45): a ring that nothing else calls",
                "47-49         3  RING2                        called only from RING1 (45), which \
                 is called only from RING2 (48): a ring that nothing else calls",
                "50-52         3  LONELY                       only itself calls it",
                "53-54         2  MANY                         called only from dead functions: \
                 USER1 (56), USER2 (59)",
                "55-57         3  USER1                        nothing calls it",
                "58-60         3  USER2                        nothing calls it",
            ],
        );
    }

    #[test]
    fn one_way_to_a_function_or_why_there_is_none() {
        let cx = ctx(SAMPLE);
        let one = |name: &str| said(&cx, Some(name), Opts::default());
        lines_in(
            &one("B"),
            &[
                "B (24-25, 2 lines): reachable, 2 steps from the top-level code",
                "top -> MAINLOOP (4) -> B (12)",
                "4  <top level>                  START(\"MAINLOOP\")   [by name: START hands $EP to \
                 Call (6)]",
                "12  MAINLOOP                     B()",
                "one shortest way. 1 place names it in all, 1 of them in reachable code (`callers \
                 B`).",
            ],
        );
        lines_in(
            &one("KEYPROC"),
            &[
                "KEYPROC (19-20, 2 lines): reachable, 1 step from the top-level code",
                "top -> KEYPROC (3)",
                "3  <top level>                  HotKeySet(\"^k\", KEYPROC)   [by name: handed to \
                 HotKeySet, which runs it]",
            ],
        );
        lines_in(
            &one("DEEPER"),
            &[
                "DEEPER (29-30, 2 lines): reachable, 3 steps from the top-level code",
                "top -> MAINLOOP (4) -> ONLYOFF (10) -> DEEPER (27)",
                "BUT every way to it runs through a place that never runs:",
                "10 in MAINLOOP: line 10 is never true: `If $G_OFF = 1 Then ONLYOFF()` - $G_OFF \
                 is 0 (declared 1, no line writes it again)",
            ],
        );
        lines_in(
            &one("LEAF"),
            &[
                "LEAF (40-41, 2 lines): DEAD - called only from HELPER (38), which is called only \
                 from SPLITMODS (35), which nothing calls",
                "HELPER                       calls it at 38; it is dead: called only from \
                 SPLITMODS (35), which nothing calls",
            ],
        );
        // The text in DirRemove keeps nothing alive, inside the function
        // or outside it; it is shown to be judged.
        lines_in(
            &one("SPLITMODS"),
            &[
                "SPLITMODS (33-36, 4 lines): DEAD - nothing calls it",
                "not counted: 16 in MAINLOOP: `DirRemove($TMP & \"splitmods\", 1)` - the text \
                 equals the name; handed to DirRemove, which takes no function",
                "not counted: 34 in SPLITMODS: `DirRemove($TMP & \"splitmods\", 1)` - the text \
                 equals the name; handed to DirRemove, which takes no function",
            ],
        );
        lines_in(
            &one("TOCK"),
            &[
                "TOCK (42-43, 2 lines): DEAD - nothing calls it",
                "not counted: 17 in MAINLOOP: `AdlibUnRegister(\"TOCK\")` - the text equals the \
                 name; AdlibUnRegister does not run it",
            ],
        );
        let never = said(
            &cx,
            None,
            Opts {
                never: true,
                ..Opts::default()
            },
        );
        lines_in(
            &never,
            &[
                "CALLS THAT NEVER RUN: 2 in reachable code (2 in own code, 0 in library code)",
                "line 10 is never true: `If $G_OFF = 1 Then ONLYOFF()` - $G_OFF is 0 (declared 1, \
                 no line writes it again) in MAINLOOP",
                "never runs: ONLYOFF (10)",
                "line 11 is always true, so the later branches of its block never run: `If $G_ON \
                 = 1 Then` - $G_ON is 1 (declared 2, no line writes it again) in MAINLOOP",
                "never runs: ELSEONLY (14)",
            ],
        );
    }

    /// A global is a constant only when the line that declares it at the
    /// top level is the only one that gives it a value.
    #[test]
    fn what_counts_as_a_constant() {
        let cx = ctx("Global $A = 0\n\
             Global $B = 0\n\
             Global $C\n\
             Global $D = 0\n\
             Enum $E0, $E1\n\
             MAIN()\n\
             Func MAIN()\n\
             Global $LATE = 0\n\
             If $A = 1 Then FA()\n\
             If $B = 1 Then FB()\n\
             If $C = 1 Then FC()\n\
             If $D = 1 Then FD()\n\
             If $E1 = 0 Then FE()\n\
             If $LATE = 1 Then FL()\n\
             SET($D)\n\
             EndFunc\n\
             Func SET(ByRef $X)\n\
             $X = 1\n\
             $B = 1\n\
             EndFunc\n\
             Func FA()\nEndFunc\nFunc FB()\nEndFunc\nFunc FC()\nEndFunc\nFunc FD()\nEndFunc\n\
             Func FE()\nEndFunc\nFunc FL()\nEndFunc\n");
        let r = cx.reach();
        let strict = |name: &str| cx.strict().live[cx.ix.find_func(name).unwrap() as usize];
        // Declared 0 and never written; never given a value (it holds "",
        // and "" = 1 is false); the second member of an Enum is 1.
        assert!(!strict("FA") && !strict("FC") && !strict("FE"));
        // Written in another function; written through a ByRef parameter;
        // declared inside a function (it holds "" before that line runs,
        // but the line is not at the top level: left open).
        assert!(strict("FB") && strict("FD") && strict("FL"));
        assert!(
            ["FA", "FB", "FC", "FD", "FE", "FL"]
                .iter()
                .all(|n| r.live(cx.ix.find_func(n).unwrap()))
        );
    }

    #[test]
    fn reach_in_the_real_original() {
        let Some(cx) = real() else {
            return;
        };
        let ix = &cx.ix;
        let r = cx.reach();
        let f = |n: &str| ix.find_func(n).unwrap();
        let site = |n: &str| &ix.calls[r.by[f(n) as usize].unwrap() as usize];
        // The last line starts the program: `NMAIN("mainloop")`.
        assert_eq!(
            (site("MAINLOOP").line, r.depth[f("MAINLOOP") as usize]),
            (78572, 1)
        );
        // A bare name in HotKeySet (38282), a name handed to NRUN (43281),
        // a name handed on to ObjEvent (68419).
        assert_eq!(site("KEYPROC1").line, 38282);
        assert_eq!(site("_CREATEIMAGELIST").line, 43281);
        assert_eq!(site("CHECKERROR").line, 68419);
        // Has callers, and cannot run: the callers are dead.
        for name in [
            "SETTRADETRIGGER",
            "SCANALIENFOLDER",
            "INTEGRATEMOD",
            "MODCOLLECTGUIDS",
            "MODCOLLECTSCANNER",
            "MODCOLLECTFIXMOD",
            "RECURSEVALUES",
            "GETCOSTSFARMSFACTORIES",
            "SPLITMODS",
            "ISMOD",
        ] {
            assert!(!r.live(f(name)), "{name}");
        }
        assert_eq!(
            r.why_dead(ix, f("INTEGRATEMOD")),
            "called only from SCANALIENFOLDER (48099), which nothing calls"
        );
        // 74382 `DirRemove($APPTEMP & "splitmods", 1)` is a text.
        let texts: Vec<u32> = ix
            .calls
            .iter()
            .filter(|c| c.callee == f("SPLITMODS") && c.kind == CallKind::ByNameMaybe)
            .map(|c| c.line)
            .collect();
        assert_eq!(texts, [74382]);
        // The totals for the program's own code.
        let own: Vec<u32> = (0..ix.funcs.len() as u32)
            .filter(|&g| ix.is_own(g))
            .collect();
        let dead: Vec<u32> = own.iter().copied().filter(|&g| !r.live(g)).collect();
        let lines: u32 = dead.iter().map(|&g| ix.funcs[g as usize].len()).sum();
        assert_eq!((own.len(), dead.len(), lines), (779, 167, 5377));
        // 59594: `$G_DLC_WARNING = 1`, declared 0 at 39614, never written.
        let strict = cx.strict();
        let never: Vec<(u32, u32)> = strict
            .never
            .iter()
            .map(|(k, nv)| (ix.calls[*k as usize].line, ix.stmts[nv.stmt].line))
            .filter(|(l, _)| (59594..=59600).contains(l))
            .collect();
        assert!(
            !never.is_empty() && never.iter().all(|n| *n == (59599, 59594)),
            "{never:?}"
        );
        // No function of the file is reachable only behind such a line.
        assert!((0..ix.funcs.len() as u32).all(|g| r.live(g) == strict.live[g as usize]));
    }
}
