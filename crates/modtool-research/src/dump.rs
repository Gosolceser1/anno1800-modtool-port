//! `dump`: what the tool knows, as tab-separated lines without headers, so
//! that all of it can be compared with another reading in one run. The
//! numbers come from the code that `callers`, `global` and `about` print
//! with: nothing is counted a second time here.

use std::fmt::Write;

use crate::au3::{Index, K, VarRef, arg_ranges, builtin_maker, skip_index, text_of, writes_of};
use crate::cmd::{call_tally, tally};
use crate::{Ctx, au3};

/// The words `dump` takes.
pub const KINDS: &str = "functions, globals, calls, controls";

pub fn dump(cx: &Ctx, what: &str, out: &mut String) -> Result<(), String> {
    match what.trim() {
        "functions" => functions(cx, out),
        "globals" => globals(cx, out),
        "calls" => calls(cx, out),
        "controls" => controls(cx, out),
        other => {
            return Err(format!("dump needs one of: {KINDS}; got `{other}`"));
        }
    }
    Ok(())
}

/// NAME, first line, last line, direct calls, places that name it as a text
/// for a call by name (AdlibRegister, HotKeySet, GUIRegisterMsg, Call ...);
/// then two more: places that hand the bare name on as a value, and places
/// where the same word stands as a text outside such a call (a call by name
/// only perhaps).
fn functions(cx: &Ctx, out: &mut String) {
    let ix = &cx.ix;
    let t = call_tally(ix, None);
    for (f, n) in ix.funcs.iter().zip(&t) {
        w!(
            out,
            "{}\t{}\t{}\t{}\t{}\t{}\t{}",
            f.name,
            f.start,
            f.end,
            n[0],
            n[1],
            n[2],
            n[3]
        );
    }
}

/// $NAME, declaring line (0: none), kind, writer lines (assignments and
/// changes through a ByRef parameter), reader lines, the value of a
/// constant; then how many of the writer lines change it through a ByRef
/// parameter, and how many assign to it themselves (a line can do both).
fn globals(cx: &Ctx, out: &mut String) {
    let ix = &cx.ix;
    let fx = cx.facts();
    let mut by: Vec<Vec<&VarRef>> = vec![Vec::new(); ix.var_names.len()];
    for r in &ix.refs {
        if ix.globals.contains(&r.var) {
            by[r.var as usize].push(r);
        }
    }
    let mut vars: Vec<u32> = ix.globals.iter().copied().collect();
    vars.sort_by_key(|&v| &ix.var_names[v as usize]);
    for v in vars {
        let t = tally(ix, fx, v, &by[v as usize]);
        w!(
            out,
            "${}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            ix.var_names[v as usize],
            t.decls.first().copied().unwrap_or(0),
            t.kind.word(),
            t.writer_lines(),
            t.reader_lines(),
            t.value.as_deref().unwrap_or(""),
            t.byref_lines(ix).len(),
            t.direct
        );
    }
}

/// CALLER (or <top>), line, CALLEE: one line for each direct call of a
/// function of the file, the program's own or a library's.
fn calls(cx: &Ctx, out: &mut String) {
    let ix = &cx.ix;
    for c in ix.calls.iter().filter(|c| c.kind == au3::CallKind::Call) {
        let caller = c
            .caller
            .map_or("<top>", |f| ix.funcs[f as usize].name.as_str());
        w!(
            out,
            "{caller}\t{}\t{}",
            c.line,
            ix.funcs[c.callee as usize].name
        );
    }
}

/// One creation of a window or a control that a variable takes.
pub struct Made {
    /// The variable, with its index as written: `$BTN`, `$TABS[$I]`.
    pub name: String,
    pub stmt: usize,
    /// `Button`, `Input` ...; `Button via _GUICTRLCREATEBUTTONTIP` when a
    /// function of the file makes it; the name of the call when the kind
    /// cannot be told.
    pub kind: String,
    /// The text argument as written; empty for a kind that has none.
    pub text: String,
}

/// Every statement that gives a variable a window or a control.
pub fn made(ix: &Index) -> Vec<Made> {
    let mut out = Vec::new();
    for &(_, si) in &ix.gui {
        let st = &ix.stmts[si as usize];
        let Some(&(p, _)) = writes_of(st).first() else {
            continue;
        };
        let after = skip_index(st, p + 1);
        let Some(at) =
            (after..st.toks.len()).find(|&i| st.toks[i].k == K::Ident && st.is_op(i + 1, "("))
        else {
            continue;
        };
        let call = st.t(at);
        let maker = ix.maker(call);
        let kind = match (&maker, builtin_maker(call).is_some()) {
            (Some(m), true) => m.kind.clone(),
            (Some(m), false) => format!("{} via {call}", m.kind),
            (None, _) => call.to_string(),
        };
        let text = maker
            .and_then(|m| m.text)
            .and_then(|t| arg_ranges(st, at).get(t).copied())
            .map_or(String::new(), |(a, b)| text_of(st, a, b).to_string());
        out.push(Made {
            name: text_of(st, p, after).to_string(),
            stmt: si as usize,
            kind,
            text,
        });
    }
    out
}

/// $NAME or $NAME[index], creating line, creating function (or <top>),
/// kind, the text argument as written.
fn controls(cx: &Ctx, out: &mut String) {
    let ix = &cx.ix;
    for m in made(ix) {
        let st = &ix.stmts[m.stmt];
        let func = st
            .func
            .map_or("<top>", |f| ix.funcs[f as usize].name.as_str());
        w!(
            out,
            "{}\t{}\t{func}\t{}\t{}",
            m.name,
            st.line,
            m.kind,
            m.text
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::ctx;

    const SAMPLE: &str = r#"Global $BTSAVE, $LIST[1], $TABS[4], $C_ONE = 1
Global Const $C_CLOSE = + -3
Enum $E_A, $E_B
$IMPLICIT = 5
Func BUILD()
$WIN = GUICreate("Title", 300, 200)
$BTSAVE = GUICtrlCreateButton(GT("Save"), 1, 2, 80, 25)
Local $IN = _GUICTRLCREATEINPUT("", 1, 2, 3, 4)
$TABS[$E_B] = GUICtrlCreateTab(1, 2, 3, 4)
$FRAME = _FRAME("Frame", 1, 2)
$ODD = _GUIODD_CREATE(1)
Local $W2 = LAYERED("Top", 10)
GUICtrlCreateLabel("no name", 1, 2)
ADD($LIST, $C_ONE)
HotKeySet("^s", "BUILD")
EndFunc
Func _GUICTRLCREATEINPUT($TEXT, $L, $T, $W, $H)
$RET = GUICtrlCreateInput($TEXT, $L, $T, $W, $H)
Return $RET
EndFunc
Func _FRAME($TEXT, $L, $T)
GUICtrlCreateLabel($TEXT, $L, $T)
Return _GUICTRLCREATEINPUT($TEXT, $L + 1, $T + 1, 5, 5)
EndFunc
Func _GUIODD_CREATE($N)
If $N Then Return GUICtrlCreateButton("a", 1, 1)
Return GUICtrlCreateLabel("b", 1, 1)
EndFunc
Func ADD(ByRef $ARR, $V)
$ARR[0] = $V
EndFunc
Func LAYERED($TOP, $W)
If $W = 0 Then Return
Local $NEW = 0
$NEW = GUICreate("", $W, 20)
GUICtrlCreateLabel($TOP, 1, 2)
Return $NEW
EndFunc
BUILD()
"#;

    fn lines(cx: &Ctx, what: &str) -> Vec<String> {
        let mut out = String::new();
        dump(cx, what, &mut out).unwrap();
        out.lines().map(str::to_string).collect()
    }

    #[test]
    fn functions_and_calls() {
        let cx = ctx(SAMPLE);
        assert_eq!(
            lines(&cx, "functions"),
            [
                // One direct call at the top level, and named once for a hotkey.
                "BUILD\t5\t16\t1\t1\t0\t0",
                "_GUICTRLCREATEINPUT\t17\t20\t2\t0\t0\t0",
                "_FRAME\t21\t24\t1\t0\t0\t0",
                "_GUIODD_CREATE\t25\t28\t1\t0\t0\t0",
                "ADD\t29\t31\t1\t0\t0\t0",
                "LAYERED\t32\t38\t1\t0\t0\t0",
            ]
        );
        assert_eq!(
            lines(&cx, "calls"),
            [
                "BUILD\t8\t_GUICTRLCREATEINPUT",
                "BUILD\t10\t_FRAME",
                "BUILD\t11\t_GUIODD_CREATE",
                "BUILD\t12\tLAYERED",
                "BUILD\t14\tADD",
                "_FRAME\t23\t_GUICTRLCREATEINPUT",
                "<top>\t39\tBUILD",
            ]
        );
        // The same numbers as `callers` prints.
        let mut out = String::new();
        crate::cmd::callers(&cx, "BUILD", &mut out);
        assert!(out.starts_with("BUILD (5-16): 1 calls, 1 by name"), "{out}");
        assert!(dump(&cx, "nothing", &mut String::new()).is_err());
    }

    #[test]
    fn globals_with_kind_counts_and_value() {
        let cx = ctx(SAMPLE);
        assert_eq!(
            lines(&cx, "globals"),
            [
                // name, declared, kind, writer lines, reader lines, value, ByRef
                // writer lines, direct writer lines
                "$BTSAVE\t1\tglobal\t1\t0\t\t0\t1",
                "$C_CLOSE\t2\tconst\t0\t0\t-3\t0\t0",
                "$C_ONE\t1\tglobal\t0\t1\t1\t0\t0",
                "$E_A\t3\tenum\t0\t0\t0\t0\t0",
                "$E_B\t3\tenum\t0\t1\t1\t0\t0",
                "$IMPLICIT\t0\timplicit\t1\t0\t\t0\t1",
                "$LIST\t1\tglobal\t1\t1\t\t1\t0",
                "$TABS\t1\tglobal\t1\t0\t\t0\t1",
            ]
        );
        // The same numbers as `global` prints.
        let mut out = String::new();
        crate::cmd::global(&cx, "LIST", &mut out);
        assert!(
            out.contains("WRITERS: 1 line in 1 place, all through a ByRef parameter"),
            "{out}"
        );
        assert!(out.contains("READERS: 1 line in 1 place"), "{out}");
    }

    #[test]
    fn controls_with_kind_and_text() {
        let cx = ctx(SAMPLE);
        assert_eq!(
            lines(&cx, "controls"),
            [
                "$WIN\t6\tBUILD\tGUI\t\"Title\"",
                "$BTSAVE\t7\tBUILD\tButton\tGT(\"Save\")",
                // Through a function of the file that returns the control.
                "$IN\t8\tBUILD\tInput via _GUICTRLCREATEINPUT\t\"\"",
                // A Tab has no text; the index is kept as written.
                "$TABS[$E_B]\t9\tBUILD\tTab\t",
                // Two steps: _FRAME returns what _GUICTRLCREATEINPUT makes.
                "$FRAME\t10\tBUILD\tInput via _FRAME\t\"Frame\"",
                // Its two Returns give different kinds: the kind is not told.
                "$ODD\t11\tBUILD\t_GUIODD_CREATE\t",
                // A function with another name that returns a window; its
                // title is not one of its parameters.
                "$W2\t12\tBUILD\tGUI via LAYERED\t",
                "$RET\t18\t_GUICTRLCREATEINPUT\tInput\t$TEXT",
                "$NEW\t35\tLAYERED\tGUI\t\"\"",
            ]
        );
        let ix = &cx.ix;
        let kind = |n: &str| ix.maker(n).map(|m| (m.kind, m.text));
        assert_eq!(kind("_FRAME"), Some(("Input".to_string(), Some(0))));
        assert_eq!(kind("LAYERED"), Some(("GUI".to_string(), None)));
        assert_eq!(kind("_GUIODD_CREATE"), None);
        assert_eq!(kind("ADD"), None);
        assert_eq!(
            kind("GUICtrlCreateListView"),
            Some(("ListView".to_string(), Some(0)))
        );
        assert_eq!(
            kind("GUICtrlCreateProgress"),
            Some(("Progress".to_string(), None))
        );
        assert_eq!(kind("GUICtrlSetData"), None);
    }
}
