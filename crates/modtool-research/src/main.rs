//! `modtool_research`: questions about the decompiled original program and
//! about the port's citations of it, one command each.

/// Writes one line into the output text.
macro_rules! w {
    ($out:expr, $($arg:tt)*) => { let _ = writeln!($out, $($arg)*); };
}

mod au3;
mod cmd;
mod cond;
mod dump;
mod effects;
mod expr;
mod flow;
mod loops;
mod modops;
mod port;
mod reach;
mod rust;
mod takes;

use std::cell::OnceCell;
use std::io::Write;
use std::path::{Path, PathBuf};

use au3::Index;
use port::SrcFile;

const HELP: &str = "\
modtool_research - look things up in the decompiled original and in the port

  about <word|line> [--no-names]
                         everything about a name or a line, one screen. For a name: what
                         points at its lines, then (`~`) what only names it as the original
                         writes it; --no-names leaves those out. For a line: the comments
                         that give its number or a range around it, the rows of the port's
                         data that name it, and when nothing does the cited lines next to it
                           modtool_research about OUTPUTBUILDMENU
                           modtool_research about 54603
  func <NAME> [--full]   a function as a short outline (--full: the numbered source)
                           modtool_research func FINDTRIGGERS
  callers <NAME>         who calls it, also by name (AdlibRegister, GUICtrlSetOnEvent, ...);
                         for a built-in of AutoIt (Run, FileDelete, MsgBox): its real calls,
                         the word alone before `(`, not NRUN( and not a text
                           modtool_research callers MENUSUSING
                           modtool_research callers Run
  callers --count <NAME> [NAME ...]
                         one line for each name: its calls in own code and in library code.
                         The sure way to count calls (`where Run(` counts lines of text)
                           modtool_research callers --count Run RunWait ShellExecute
  callees <NAME>         what it calls
                           modtool_research callees CREATEMOD
  global <NAME>          a global: declaration, its value when it is a constant (an Enum
                         member, a Const), writers and readers by function, and every
                         hand-over to a ByRef parameter with what the called function does
                           modtool_research global G_USEDGUIDS
  writes [FUNC]          where the original writes mod XML: <ModOp ...> in a string, a ModOp
                         node made with _XMLCREATECHILDWATTR, an attribute set on a ModOp;
                         with Type, GUID and Path as written
                           modtool_research writes OUTPUTBUILDMENU
  cover [--uncited [--reachable]] [--func NAME] [--no-names]
                         how much of the original the port points at: line numbers in
                         comments, and line numbers in the port's data (`line: N` in a
                         ControlSpec row; kind `table`). A function that is only named,
                         without a line number, is marked `~`; --no-names leaves that out.
                         --uncited: the functions no line of which is cited, then those
                         that only table rows point into; with --reachable only those
                         of them that can run (see `reach`)
                           modtool_research cover --uncited --reachable
  reach                  which functions can run at all: counts of reachable and dead ones,
                         what counts as a way into a function and what does not, the
                         functions reachable only behind a condition that is never true,
                         and the texts that only equal the name of a dead function
  reach --dead           the dead functions: range, lines, the lines the port cites all
                         the same, and why (nothing calls it; called only from X, which
                         nothing calls)
  reach <NAME>           one shortest way from the top-level code to the function, every
                         step with its line; or DEAD with the reason
                           modtool_research reach SETTRADETRIGGER
  reach --never          the calls in reachable code that never run: a condition around
                         them is decided by a global that only ever holds one value
  reach --takers         what takes a function: the built-ins, and the parameters and
                         variables of the file that end in one; the places where the name
                         of the function is not in the text
  port <FUNC> [--no-names]
                         every place of the port that points at a line of the function:
                         file:line, the cited lines and the comment, by crate; then the
                         rows of data, the places that only name it (`~`), the lines left
                           modtool_research port CREATEMODTAG
  cites [--bad] [--all] [--skipped] [--tables]
                         check the line numbers cited in the Rust comments; --bad: only
                         the wrong ones; --all: every one; --skipped: numbers not taken
                         as citations, with the reason; --tables: the line numbers in the
                         port's data, each checked against the function its row names
                           modtool_research cites --bad
  where <text>           the same text in the original, the port and the docs
                           modtool_research where Multiple triggers found
  effects <FUNC|line> [--deep] [--depth N]
                         what a function does, each row with its line: FILES (with the path
                         as far as constants and never-rewritten globals fix it), INI/TXT
                         (lines written into a file, settings, registry), GLOBALS it changes
                         that another function reads, SCREEN (controls and windows changed),
                         ASKS (messages and questions, with the branch each answer takes),
                         OTHER (ends the program, timers, hotkeys, other programs); then the
                         functions it calls and the totals, or `none` in words. --deep: the
                         same for every function it calls, to the end, each once; --depth N:
                         N calls deep
                           modtool_research effects ASKOVERWRITE
                           modtool_research effects SAVESHIPYARDS --depth 1
  effects --dialogs      the functions that `effects` reads as a message or a question:
                         they show a text of their caller in a window and wait
  idle [FUNC]            Cases that are true when the message is 0 (nothing happened): they
                         compare the message with a global that never gets a value; with the
                         handler, whether message 0 gets there, and the Cases it starves
                           modtool_research idle VEHICLE_EDITOR
  at <line>              the function around a line; every block around it, outermost first
                         (If, ElseIf, Else, For, While, Do, With, Select/Switch and the
                         Case), each with its own line; how its loop reads the message, and
                         every Case of the Select/Switch blocks around the line, up to it.
                         For a line outside every function: where it stands in the start-up
                         code
                           modtool_research at 74121
  dump <functions|globals|calls|controls>
                         what the tool knows as tab-separated lines without headers, to
                         compare all of it with another reading in one run
                           modtool_research dump globals
  source <file>          remember where the original is, for later runs

options, before or after the command:
  --source <file>   the original (.au3, or a numbered copy with `NNNNN: text` lines)
  --root <dir>      the port's folder (default: the workspace around the current folder)
  --own-from <n>    first line of the program's own code (default: found by itself)
  --max <n>         how many rows a list may have (default differs by list)

The original is looked for in this order: --source, the environment variable
MODTOOL_RESEARCH_SOURCE, <root>/_research/autoit/AssetEditor.decoded.au3, the file
that `source <file>` named. Line numbers are the line numbers of that file.";

/// First place of `needle` in `hay`, letters compared without case.
pub fn find_ci(hay: &str, needle: &str) -> Option<usize> {
    let (h, n) = (hay.as_bytes(), needle.as_bytes());
    if n.is_empty() || h.len() < n.len() {
        return None;
    }
    let (lo, up) = (n[0].to_ascii_lowercase(), n[0].to_ascii_uppercase());
    (0..=h.len() - n.len())
        .find(|&i| (h[i] == lo || h[i] == up) && h[i..i + n.len()].eq_ignore_ascii_case(n))
}

/// Does `hay` hold `needle` as a whole word, without regard to case?
pub fn has_word_ci(hay: &str, needle: &str) -> bool {
    let b = hay.as_bytes();
    let id = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
    let mut from = 0;
    while let Some(p) = find_ci(&hay[from..], needle) {
        let (s, e) = (from + p, from + p + needle.len());
        if (s == 0 || !id(b[s - 1])) && (e == b.len() || !id(b[e])) {
            return true;
        }
        from = s + 1;
        while !hay.is_char_boundary(from) {
            from += 1;
        }
    }
    false
}

/// A text cut to `max` characters, with `...` when something was cut.
pub fn clip(s: &str, max: usize) -> String {
    let s = s.trim();
    if s.chars().count() <= max {
        return s.to_string();
    }
    let cut: String = s.chars().take(max.saturating_sub(3)).collect();
    format!("{cut}...")
}

pub struct Ctx {
    pub ix: Index,
    pub root: Option<PathBuf>,
    pub max: Option<usize>,
    rs: OnceCell<Vec<SrcFile>>,
    docs: OnceCell<Vec<SrcFile>>,
    cites: OnceCell<(Vec<port::Cite>, Vec<port::Skipped>)>,
    rows: OnceCell<Vec<port::Row>>,
    named: OnceCell<Vec<port::Named>>,
    facts: OnceCell<flow::Facts>,
    reach: OnceCell<reach::Reach>,
    strict: OnceCell<reach::Strict>,
}

impl Ctx {
    pub fn new(ix: Index, root: Option<PathBuf>, max: Option<usize>) -> Ctx {
        Ctx {
            ix,
            root,
            max,
            rs: OnceCell::new(),
            docs: OnceCell::new(),
            cites: OnceCell::new(),
            rows: OnceCell::new(),
            named: OnceCell::new(),
            facts: OnceCell::new(),
            reach: OnceCell::new(),
            strict: OnceCell::new(),
        }
    }
    /// A context with made-up sources and docs of a port, for tests.
    #[cfg(test)]
    pub fn with_port(mut self, rs: &[(&str, &str)], docs: &[(&str, &str)]) -> Ctx {
        let files = |list: &[(&str, &str)]| {
            list.iter()
                .map(|(rel, text)| SrcFile {
                    rel: rel.to_string(),
                    text: text.to_string(),
                })
                .collect::<Vec<_>>()
        };
        self.root = Some(PathBuf::from("."));
        self.rs = OnceCell::from(files(rs));
        self.docs = OnceCell::from(files(docs));
        self
    }
    /// Facts about the whole original that several commands share.
    pub fn facts(&self) -> &flow::Facts {
        self.facts.get_or_init(|| flow::Facts::new(&self.ix))
    }
    /// Which functions a way leads to from the top-level code.
    pub fn reach(&self) -> &reach::Reach {
        self.reach.get_or_init(|| reach::Reach::new(&self.ix))
    }
    /// The places in reachable code that never run, and what is reached
    /// without them.
    pub fn strict(&self) -> &reach::Strict {
        self.strict
            .get_or_init(|| self.reach().strict(&self.ix, self.facts()))
    }
    fn root(&self) -> &Path {
        match &self.root {
            Some(r) => r,
            None => fail(
                "the port was not found: run inside the workspace (a folder with Cargo.toml \
                 and crates/) or give --root <dir>",
            ),
        }
    }
    pub fn rs(&self) -> &[SrcFile] {
        self.rs.get_or_init(|| port::load_rs(self.root()))
    }
    pub fn docs(&self) -> &[SrcFile] {
        self.docs.get_or_init(|| port::load_docs(self.root()))
    }
    pub fn cites(&self) -> &[port::Cite] {
        &self.all_cites().0
    }
    /// Numbers in comments that were not taken as citations.
    pub fn skipped(&self) -> &[port::Skipped] {
        &self.all_cites().1
    }
    /// The struct literals of the port that name a line of the original.
    pub fn rows(&self) -> &[port::Row] {
        self.rows.get_or_init(|| port::rows(self.rs()))
    }
    /// The places that hold the name of a function of the original.
    pub fn named(&self) -> &[port::Named] {
        self.named.get_or_init(|| port::named(&self.ix, self.rs()))
    }
    fn all_cites(&self) -> &(Vec<port::Cite>, Vec<port::Skipped>) {
        self.cites
            .get_or_init(|| port::all_cites(&self.ix, self.rs()))
    }
}

fn fail(msg: &str) -> ! {
    eprintln!("modtool_research: {msg}");
    std::process::exit(2);
}

fn find_root(given: Option<String>) -> Option<PathBuf> {
    if let Some(g) = given.or_else(|| std::env::var("MODTOOL_RESEARCH_ROOT").ok()) {
        return Some(PathBuf::from(g));
    }
    let mut dir = std::env::current_dir().ok()?;
    loop {
        if dir.join("crates").is_dir() && dir.join("Cargo.toml").is_file() {
            return Some(dir);
        }
        if !dir.pop() {
            return None;
        }
    }
}

fn remembered() -> PathBuf {
    std::env::temp_dir().join("modtool_research.source")
}

/// Where the original is, and how it was found. In this order: `--source`,
/// the environment, the port's own folder, the file `source <file>` wrote.
fn locate_source(given: Option<String>, root: Option<&Path>) -> Result<(PathBuf, String), String> {
    let mut candidates: Vec<(String, PathBuf)> = Vec::new();
    if let Some(g) = given {
        candidates.push(("--source".into(), g.into()));
    } else {
        if let Ok(e) = std::env::var("MODTOOL_RESEARCH_SOURCE") {
            candidates.push(("MODTOOL_RESEARCH_SOURCE".into(), e.into()));
        }
        if let Some(r) = root {
            for rel in ["_research/autoit", "_research/extracted/autoit"] {
                let p = r.join(rel).join("AssetEditor.decoded.au3");
                candidates.push(("the port's folder".into(), p));
            }
        }
        if let Ok(p) = std::fs::read_to_string(remembered()) {
            let how = format!("named in {}", remembered().display());
            candidates.push((how, p.trim().into()));
        }
    }
    let mut tried = Vec::new();
    for (how, p) in candidates {
        if p.is_file() {
            return Ok((p, how));
        }
        tried.push(format!("  {} ({how})", p.display()));
    }
    Err(format!(
        "the original was not found. Give --source <file>, or once: modtool_research source <file>\n\
         looked for:\n{}",
        if tried.is_empty() {
            "  nothing to look for".to_string()
        } else {
            tried.join("\n")
        }
    ))
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut take = |name: &str| -> Option<String> {
        let at = args.iter().position(|a| a == name)?;
        if at + 1 >= args.len() {
            fail(&format!("{name} needs a value"));
        }
        args.remove(at);
        Some(args.remove(at))
    };
    let source = take("--source");
    let root = take("--root");
    let own_from = take("--own-from");
    let max = take("--max");
    let number = |name: &str, v: Option<String>| -> Option<usize> {
        v.map(|v| {
            v.parse()
                .unwrap_or_else(|_| fail(&format!("{name} needs a number, got `{v}`")))
        })
    };
    let own_from = number("--own-from", own_from);
    let max = number("--max", max);
    let command = args.first().cloned().unwrap_or_default();
    if matches!(command.as_str(), "" | "help" | "--help" | "-h") {
        println!("{HELP}");
        // Say which files a command would read, so nobody has to guess.
        let root = find_root(root);
        match &root {
            Some(r) => println!("\nthe port:     {}", r.display()),
            None => println!("\nthe port:     not found from here (give --root)"),
        }
        match locate_source(source, root.as_deref()) {
            Ok((p, how)) => println!("the original: {} ({how})", p.display()),
            Err(e) => println!("the original: {e}"),
        }
        return;
    }
    args.remove(0);
    if command == "source" {
        let Some(file) = args.first() else {
            fail("source needs a file");
        };
        let full = std::fs::canonicalize(file)
            .unwrap_or_else(|e| fail(&format!("cannot open {file}: {e}")));
        let full = full.display().to_string();
        let full = full.trim_start_matches(r"\\?\");
        if let Err(e) = std::fs::write(remembered(), full) {
            fail(&format!("cannot write {}: {e}", remembered().display()));
        }
        println!("remembered in {}: {full}", remembered().display());
        return;
    }

    let root = find_root(root);
    let (path, _) = locate_source(source, root.as_deref()).unwrap_or_else(|e| fail(&e));
    let bytes = std::fs::read(&path)
        .unwrap_or_else(|e| fail(&format!("cannot read {}: {e}", path.display())));
    let mut ix = Index::parse(&String::from_utf8_lossy(&bytes));
    if let Some(n) = own_from {
        ix.own_from = n as u32;
    }
    let cx = Ctx::new(ix, root, max);

    let mut out = String::new();
    if let Err(e) = run(&cx, &command, args, &mut out) {
        fail(&e);
    }
    let _ = std::io::stdout().lock().write_all(out.as_bytes());
    let _ = std::io::stdout().flush();
    // Leave without freeing the index piece by piece.
    std::process::exit(0);
}

/// Runs one command; its answer goes into `out`.
fn run(cx: &Ctx, command: &str, mut args: Vec<String>, out: &mut String) -> Result<(), String> {
    let flag = |args: &mut Vec<String>, name: &str| -> bool {
        let before = args.len();
        args.retain(|a| a != name);
        args.len() != before
    };
    let need = |args: &[String], what: &str| -> Result<String, String> {
        if args.is_empty() {
            return Err(format!(
                "{command} needs {what}; see `modtool_research help`"
            ));
        }
        Ok(args.join(" "))
    };
    match command {
        "about" => {
            let no_names = flag(&mut args, "--no-names");
            cmd::about(cx, &need(&args, "a name or a line number")?, no_names, out)
        }
        "func" => {
            let full = flag(&mut args, "--full");
            cmd::func(cx, &need(&args, "a function name")?, full, out)
        }
        "callers" => {
            if flag(&mut args, "--count") {
                if args.is_empty() {
                    return Err("callers --count needs one or more names".into());
                }
                cmd::callers_count(cx, &args, out)
            } else {
                cmd::callers(cx, &need(&args, "a function name")?, out)
            }
        }
        "callees" => cmd::callees(cx, &need(&args, "a function name")?, out),
        "global" => cmd::global(cx, &need(&args, "a variable name")?, out),
        "writes" => cmd::writes(cx, args.first().map(String::as_str), out),
        "port" => {
            let no_names = flag(&mut args, "--no-names");
            cmd::port_func(cx, &need(&args, "a function name")?, no_names, out)
        }
        "reach" => {
            let opts = reach::Opts {
                dead: flag(&mut args, "--dead"),
                takers: flag(&mut args, "--takers"),
                never: flag(&mut args, "--never"),
            };
            reach::reach(cx, args.first().map(String::as_str), &opts, out)
        }
        "cover" => {
            let uncited = flag(&mut args, "--uncited");
            let reachable = flag(&mut args, "--reachable");
            let no_names = flag(&mut args, "--no-names");
            let mut one = None;
            if let Some(at) = args.iter().position(|a| a == "--func") {
                if at + 1 >= args.len() {
                    return Err("--func needs a function name".into());
                }
                one = Some(args[at + 1].clone());
            }
            if reachable && !uncited {
                return Err("--reachable goes with --uncited: cover --uncited --reachable".into());
            }
            let list = match (uncited, reachable) {
                (false, _) => cmd::Uncited::No,
                (true, false) => cmd::Uncited::All,
                (true, true) => cmd::Uncited::Reachable,
            };
            cmd::cover(cx, list, no_names, one.as_deref(), out)
        }
        "cites" => {
            let bad = flag(&mut args, "--bad");
            let all = flag(&mut args, "--all");
            let skipped = flag(&mut args, "--skipped");
            let tables = flag(&mut args, "--tables");
            cmd::cites(cx, bad, all, skipped, tables, out)
        }
        "where" => cmd::where_(cx, &need(&args, "a text")?, out),
        "idle" => loops::idle(cx, args.first().map(String::as_str), out),
        "at" => loops::at(cx, &need(&args, "a line number")?, out),
        "dump" => dump::dump(cx, &need(&args, &format!("one of: {}", dump::KINDS))?, out)?,
        "effects" => {
            let mut opts = effects::Opts {
                deep: flag(&mut args, "--deep"),
                dialogs: flag(&mut args, "--dialogs"),
                depth: None,
            };
            if let Some(at) = args.iter().position(|a| a == "--depth") {
                let n = args.get(at + 1).and_then(|n| n.parse().ok());
                opts.depth = Some(n.ok_or("--depth needs a number")?);
                args.drain(at..at + 2);
            }
            let name = if opts.dialogs {
                String::new()
            } else {
                need(&args, "a function name or a line number")?
            };
            effects::effects(cx, &name, &opts, out)
        }
        other => {
            return Err(format!(
                "unknown command `{other}`; see `modtool_research help`"
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A context around a piece of AutoIt text, without a port.
    pub(crate) fn ctx(src: &str) -> Ctx {
        Ctx::new(Index::parse(src), None, None)
    }

    /// The real original, when it is on this machine and is the decode the
    /// known answers of the tests were read from.
    pub(crate) fn real() -> Option<Ctx> {
        let root = find_root(None);
        let Ok((path, _)) = locate_source(None, root.as_deref()) else {
            eprintln!("skipped: the original is not on this machine");
            return None;
        };
        let bytes = std::fs::read(&path).ok()?;
        let ix = Index::parse(&String::from_utf8_lossy(&bytes));
        if ix.last_line() != 78572 {
            eprintln!("skipped: {} is another decode", path.display());
            return None;
        }
        Some(Ctx::new(ix, root, None))
    }

    /// Every line of `want` stands in `out`, in this order, each as a whole
    /// line without regard to the blanks in front.
    #[track_caller]
    pub(crate) fn lines_in(out: &str, want: &[&str]) {
        let mut rest = out.lines();
        for w in want {
            assert!(
                rest.any(|l| l.trim_start() == *w),
                "missing, or not in this order: `{w}` in\n{out}"
            );
        }
    }

    #[test]
    fn find_without_case() {
        assert_eq!(find_ci("abc <modop Type", "<ModOp"), Some(4));
        assert_eq!(find_ci("abc", "abcd"), None);
        assert!(has_word_ci("call createmod()", "CREATEMOD"));
        assert!(!has_word_ci("call createmods()", "CREATEMOD"));
        assert!(!has_word_ci("xcreatemod createmod_2", "CREATEMOD"));
    }

    /// Facts about the real original, checked when it is on this machine:
    /// the ranges that the port's comments rely on, and that the block
    /// words (If, For, Select ...) pair up in every function.
    #[test]
    fn facts_of_the_real_original() {
        let root = find_root(None);
        let Ok((path, _)) = locate_source(None, root.as_deref()) else {
            eprintln!("skipped: the original is not on this machine");
            return;
        };
        let bytes = std::fs::read(&path).unwrap();
        let ix = Index::parse(&String::from_utf8_lossy(&bytes));
        if ix.last_line() != 78572 {
            eprintln!("skipped: {} is another decode", path.display());
            return;
        }
        let range = |n: &str| {
            let f = &ix.funcs[ix.find_func(n).unwrap() as usize];
            (f.start, f.end)
        };
        assert_eq!(range("OUTPUTBUILDMENU"), (54533, 54612));
        assert_eq!(range("MENUSUSING"), (47590, 47623));
        assert_eq!(range("FINDTRIGGERS"), (63313, 63482));
        let quick = ix.find_func("QUICKCHOICE").unwrap();
        let find = ix.find_func("FINDTRIGGERS").unwrap();
        assert!(ix.calls.iter().any(|c| c.callee == quick
            && c.caller == Some(find)
            && ix.lines[c.line as usize].contains("\"Multiple triggers found\"")));
        let v = ix.find_var("$G_BASEGUIDLOWEST").unwrap();
        let declared: Vec<u32> = ix
            .refs
            .iter()
            .filter(|r| r.var == v && r.decl == au3::Decl::Global)
            .map(|r| r.line)
            .collect();
        assert_eq!(declared, [38958]);
        assert_eq!(ix.lines[38958], "Global $G_BASEGUIDLOWEST = \"1400000000\"");
        // The libraries end at 38140; 774 functions start at 38200 or later.
        assert_eq!(ix.own_from, 38141);
        assert_eq!(ix.funcs.len(), 3469);
        assert_eq!(ix.funcs.iter().filter(|f| f.start >= 38141).count(), 779);
        assert_eq!(ix.funcs.iter().filter(|f| f.start >= 38200).count(), 774);
        // The entry: `NMAIN("mainloop")` in the last line names MAINLOOP.
        let main_loop = ix.find_func("MAINLOOP").unwrap();
        assert!(
            ix.calls
                .iter()
                .any(|c| c.callee == main_loop && c.line == 78572)
        );
        // Block words pair up in every function, the libraries included.
        let mut wrong = Vec::new();
        for f in &ix.funcs {
            let mut depth = 0i32;
            for st in &ix.stmts[f.stmts.0 as usize + 1..f.stmts.1 as usize] {
                let (opens, branch, closes) = flow::block_effect(st);
                if (branch || closes) && depth == 0 {
                    wrong.push(format!("{} line {}: nothing open", f.name, st.line));
                    break;
                }
                depth += i32::from(opens) - i32::from(closes);
            }
            if depth != 0 {
                wrong.push(format!("{}: {depth} blocks left open", f.name));
            }
        }
        assert!(
            wrong.is_empty(),
            "{} functions: {:?}",
            wrong.len(),
            &wrong[..wrong.len().min(8)]
        );
    }

    #[test]
    fn clip_counts_characters() {
        assert_eq!(clip("  abc  ", 10), "abc");
        assert_eq!(clip("abcdefghij", 6), "abc...");
        assert_eq!(
            clip("\u{2013}\u{2013}\u{2013}\u{2013}", 4),
            "\u{2013}\u{2013}\u{2013}\u{2013}"
        );
    }
}
