//! `effects`: what a function does that can be seen from outside it: the
//! files it touches, the lines it writes into text files, the globals it
//! changes that another function reads, what it changes on the screen, what
//! it tells or asks the user, and what else reaches out of the program.
//!
//! Every row comes from a call or an assignment that stands in the text of
//! the function. Nothing is run. Where the text does not fix a thing - the
//! file a handle belongs to when two lines may have opened it, the control
//! that was made last when a called function makes controls too - the row
//! says so and names the lines it may be.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write;
use std::rc::Rc;

use crate::au3::{
    ASSIGN_OPS, CallKind, Decl, Index, K, Stmt, arg_ranges, closing, item_end, return_at,
    signed_number, skip_index, text_of, writes_of,
};
use crate::cmd::count;
use crate::dump::{Made, made};
use crate::expr::{Event, Piece, Reached, Scope, Value, World, hole_var, strip_brackets, then_at};
use crate::flow::{Facts, block_effect};
use crate::{Ctx, clip};

// ------------------------------------------------------------ the calls

/// What a built-in call does.
#[derive(Clone, Copy)]
enum Prim {
    /// `FileOpen(path, mode)`.
    Open,
    Close,
    /// Through a handle or on a file name: it writes (or reads), and which
    /// argument is the text written.
    Through(bool, usize),
    /// One path: what is done with it, and which argument it is.
    Path(&'static str, usize),
    /// From one path to another: what, from, to, and the flag argument.
    Pair(&'static str, usize, usize, usize),
    /// A program is started: which argument names it.
    Run(usize),
    Ini(&'static str),
    Reg(&'static str),
    /// A message or a question: the arguments that are texts, with what
    /// each is.
    Ask(&'static [(usize, &'static str)]),
    Other(&'static str),
}

const NONE: usize = usize::MAX;

/// The built-in functions that reach out of the program, from the function
/// list of the AutoIt help.
fn prim(up: &str) -> Option<Prim> {
    Some(match up {
        "FILEOPEN" => Prim::Open,
        "FILECLOSE" => Prim::Close,
        "FILEREAD" | "FILEREADLINE" | "FILEREADTOARRAY" => Prim::Through(false, NONE),
        "FILEWRITE" | "FILEWRITELINE" => Prim::Through(true, 1),
        "FILECOPY" => Prim::Pair("copy", 0, 1, 2),
        "FILEMOVE" => Prim::Pair("move", 0, 1, 2),
        "DIRCOPY" => Prim::Pair("copy folder", 0, 1, 2),
        "DIRMOVE" => Prim::Pair("move folder", 0, 1, 2),
        "FILEINSTALL" => Prim::Pair("install", 0, 1, 2),
        "FILECREATESHORTCUT" => Prim::Pair("shortcut", 0, 1, NONE),
        "FILECREATENTFSLINK" => Prim::Pair("link", 0, 1, 2),
        "INETGET" => Prim::Pair("download", 0, 1, NONE),
        "FILEDELETE" | "FILERECYCLE" => Prim::Path("delete", 0),
        "DIRCREATE" => Prim::Path("make folder", 0),
        "DIRREMOVE" => Prim::Path("remove folder", 0),
        "FILEEXISTS" => Prim::Path("exists?", 0),
        "FILEGETSIZE" | "FILEGETTIME" | "FILEGETATTRIB" | "FILEGETVERSION" | "FILEGETLONGNAME"
        | "FILEGETSHORTNAME" | "FILEGETENCODING" | "DIRGETSIZE" => Prim::Path("look at", 0),
        "FILESETATTRIB" | "FILESETTIME" => Prim::Path("change", 0),
        "FILEFINDFIRSTFILE" => Prim::Path("list", 0),
        "FILECHANGEDIR" => Prim::Path("go to folder", 0),
        "SOUNDPLAY" => Prim::Path("play", 0),
        "INETREAD" => Prim::Path("download", 0),
        "RUN" | "RUNWAIT" | "SHELLEXECUTE" | "SHELLEXECUTEWAIT" => Prim::Run(0),
        "RUNAS" | "RUNASWAIT" => Prim::Run(4),
        "INIREAD" => Prim::Ini("read"),
        "INIWRITE" => Prim::Ini("write"),
        "INIDELETE" => Prim::Ini("delete"),
        "INIREADSECTION" => Prim::Ini("read section"),
        "INIREADSECTIONNAMES" => Prim::Ini("read section names"),
        "INIWRITESECTION" => Prim::Ini("write section"),
        "INIRENAMESECTION" => Prim::Ini("rename section"),
        "REGREAD" => Prim::Reg("read"),
        "REGWRITE" => Prim::Reg("write"),
        "REGDELETE" => Prim::Reg("delete"),
        "REGENUMKEY" | "REGENUMVAL" => Prim::Reg("list"),
        "MSGBOX" => Prim::Ask(&[(1, "title"), (2, "text")]),
        "INPUTBOX" => Prim::Ask(&[(0, "title"), (1, "prompt"), (2, "default")]),
        "FILEOPENDIALOG" | "FILESAVEDIALOG" => Prim::Ask(&[(0, "title"), (2, "filter")]),
        "FILESELECTFOLDER" => Prim::Ask(&[(0, "text")]),
        "PROCESSCLOSE" => Prim::Other("closes a process"),
        "HOTKEYSET" => Prim::Other("sets a hotkey"),
        "ADLIBREGISTER" => Prim::Other("starts a timer"),
        "ADLIBUNREGISTER" => Prim::Other("stops a timer"),
        "GUIREGISTERMSG" => Prim::Other("takes over a window message"),
        "ONAUTOITEXITREGISTER" => Prim::Other("names a function to run at the end"),
        "OPT" | "AUTOITSETOPTION" => Prim::Other("sets an option of AutoIt"),
        "CLIPPUT" => Prim::Other("writes the clipboard"),
        "ENVSET" => Prim::Other("sets an environment variable"),
        "SEND" | "CONTROLSEND" => Prim::Other("sends keys"),
        "MOUSECLICK" | "CONTROLCLICK" => Prim::Other("clicks"),
        "SHUTDOWN" => Prim::Other("shuts the computer down"),
        "DLLCALL" | "DLLCALLADDRESS" => Prim::Other("calls a DLL"),
        _ => return None,
    })
}

/// Library functions that take a file name and hand it to a DLL or a COM
/// object, where the text of the library does not show what happens to it:
/// (name, what is done with the file, which argument names it).
const LIB_FILES: &[(&str, &str, usize)] = &[
    ("_XMLFILEOPEN", "open xml", 0),
    ("_GDIPLUS_IMAGELOADFROMFILE", "read", 0),
    ("_GDIPLUS_BITMAPCREATEFROMFILE", "read", 0),
    ("_GDIPLUS_IMAGESAVETOFILE", "write", 1),
    ("_GDIPLUS_IMAGESAVETOFILEEX", "write", 1),
    ("_SCREENCAPTURE_CAPTURE", "write", 0),
    ("_SCREENCAPTURE_CAPTUREWND", "write", 0),
    ("_SCREENCAPTURE_SAVEIMAGE", "write", 0),
    ("_IENAVIGATE", "open in the browser", 1),
    ("_WINAPI_ADDFONTRESOURCEEX", "read", 0),
    ("_WINAPI_LOADCURSORFROMFILE", "read", 0),
];

/// Library functions that put a new XML document in place of the open one
/// without loading a file.
const DOC_MAKERS: &[&str] = &["_XMLCREATEFILE", "_XMLLOADXML"];

/// What is done to a file, strongest first: a row made from several uses
/// takes the first of these that is among them.
const VERBS: &[&str] = &[
    "delete",
    "remove folder",
    "write",
    "append",
    "move",
    "move folder",
    "copy",
    "copy folder",
    "install",
    "download",
    "make folder",
    "change",
    "shortcut",
    "link",
    "run",
    "go to folder",
    "read",
    "play",
    "list",
    "open xml",
    "open in the browser",
    "look at",
    "exists?",
];

/// The verbs that change nothing.
const READS: &[&str] = &[
    "read",
    "play",
    "list",
    "open xml",
    "open in the browser",
    "look at",
    "exists?",
    "close",
];

/// `GUICtrlSet...` calls that only style a control.
const STYLING: &[&str] = &[
    "FONT",
    "BKCOLOR",
    "COLOR",
    "DEFBKCOLOR",
    "DEFCOLOR",
    "RESIZING",
    "CURSOR",
    "LIMIT",
    "STYLE",
    "POS",
];

/// `GUISet...` calls that only style a window.
const WINDOW_STYLING: &[&str] = &[
    "GUISETBKCOLOR",
    "GUISETFONT",
    "GUISETCURSOR",
    "GUISETICON",
    "GUISETSTYLE",
    "GUISETCOORD",
    "GUISETHELP",
    "GUISETACCELERATORS",
    "GUISTARTGROUP",
];

/// `_GUICtrl<Kind>_<Verb>` library calls whose verb starts like this only
/// look at a control.
const LOOKS: &[&str] = &["GET", "FIND", "HITTEST", "SUBITEMHITTEST", "IS", "INDEXTO"];

/// `_GUICtrl<Kind>_<Verb>` library calls that show nothing by themselves.
const QUIET: &[&str] = &["BEGINUPDATE", "ENDUPDATE", "REDRAWITEMS", "INITSTORAGE"];

/// `_GUICtrl<Kind>_<Verb>` library calls with a text: the verb and which
/// argument is the text.
const LIB_TEXTS: &[(&str, usize)] = &[
    ("SETITEMTEXT", 2),
    ("ADDSTRING", 1),
    ("INSERTSTRING", 1),
    ("ADDITEM", 1),
    ("INSERTITEM", 1),
    ("SETTEXT", 1),
    ("ADDMENUITEM", 1),
];

/// Methods that change what an object holds (Scripting.Dictionary).
const MUTATORS: &[&str] = &["ADD", "REMOVE", "REMOVEALL"];

/// Library functions outside `_GUICtrl<Kind>_` that change what is on the
/// screen: (name, the argument that is the window or control, the argument
/// that is a text).
const LIB_SCREEN: &[(&str, usize, usize)] = &[
    ("_WINAPI_SETWINDOWTEXT", 0, 1),
    ("_WINAPI_SETWINDOWPOS", 0, NONE),
    ("_WINAPI_MOVEWINDOW", 0, NONE),
    ("_WINAPI_SHOWWINDOW", 0, NONE),
    ("_WINAPI_ENABLEWINDOW", 0, NONE),
    ("_WINAPI_DESTROYWINDOW", 0, NONE),
    ("_WINAPI_SETFOCUS", 0, NONE),
    ("_WINAPI_SETPARENT", 0, NONE),
    ("_WINAPI_DRAWTEXT", 0, 1),
    ("_WINAPI_FILLRECT", 0, NONE),
    ("_WINAPI_BITBLT", 0, NONE),
    ("_SENDMESSAGE", 0, NONE),
    ("_WINAPI_POSTMESSAGE", 0, NONE),
    ("_IEACTION", 0, NONE),
    ("_IECREATEEMBEDDED", NONE, NONE),
    ("_GIF_DELETEGIF", 0, NONE),
    ("_GUIIMAGELIST_BEGINDRAG", 0, NONE),
    ("_GUIIMAGELIST_ENDDRAG", NONE, NONE),
    ("_GUITOOLTIP_SETTITLE", 0, 1),
    ("_GUITOOLTIP_UPDATETIPTEXT", 0, 3),
];

/// Library functions that only style a window or draw it again.
const LIB_STYLING: &[&str] = &[
    "_WINAPI_SETLAYEREDWINDOWATTRIBUTES",
    "_WINAPI_SETWINDOWLONG",
    "_WINAPI_SETFONT",
    "_WINAPI_REDRAWWINDOW",
    "_WINAPI_INVALIDATERECT",
    "_WINAPI_UPDATEWINDOW",
];

/// How many calls deep a path, a file handle or a control is followed
/// into the functions it is handed to.
const LEVELS: u8 = 3;

/// Where a change goes that a function makes before it opens a document
/// of its own.
const OPEN_AT_CALL: &str = "the XML document that is open when this function is called";

const MAKES_CTRL: u8 = 1;
const MAKES_WIN: u8 = 2;
const SETS_WIN: u8 = 4;
const OPENS_DOC: u8 = 8;
const SAVES_DOC: u8 = 16;

/// One `NAME(` in a statement.
struct CallTok {
    stmt: usize,
    at: usize,
    up: String,
    func: Option<u32>,
    /// `.NAME(`: a method of an object.
    method: bool,
    /// It stands after the `Then` of a one-line `If`.
    inline: bool,
    /// It stands behind an `And` or an `Or` of its expression: it is only
    /// called when what stands before does not decide the result.
    after: Option<&'static str>,
}

/// The `And` or `Or` a call stands behind. AutoIt does not call what
/// stands behind an `Or` when the part before it is true, nor what stands
/// behind an `And` when the part before it is false (AutoIt help,
/// Language Reference, Operators).
fn behind(st: &Stmt, at: usize) -> Option<&'static str> {
    let mut depth = 0i32;
    // Left of a comma the tokens belong to another argument.
    let mut other_argument = false;
    for i in (0..at).rev() {
        match st.toks[i].k {
            K::Op => match st.t(i) {
                ")" | "]" => depth += 1,
                "(" | "[" if depth > 0 => depth -= 1,
                "(" | "[" => other_argument = false,
                "," if depth == 0 => other_argument = true,
                _ => {}
            },
            K::Ident if depth == 0 && !other_argument => {
                if st.t(i).eq_ignore_ascii_case("And") {
                    return Some("And");
                }
                if st.t(i).eq_ignore_ascii_case("Or") {
                    return Some("Or");
                }
                if st.t(i).eq_ignore_ascii_case("Then") {
                    return None;
                }
            }
            _ => {}
        }
    }
    None
}

// ------------------------------------------------------------- the rows

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Block {
    Files,
    Texts,
    Globals,
    Screen,
    Asks,
    Other,
}

pub const BLOCKS: [(Block, &str); 6] = [
    (Block::Files, "FILES"),
    (Block::Texts, "INI/TXT"),
    (Block::Globals, "GLOBALS"),
    (Block::Screen, "SCREEN"),
    (Block::Asks, "ASKS"),
    (Block::Other, "OTHER"),
];

/// One thing done to a file or a folder.
#[derive(Clone, Debug, Default)]
pub struct FileRow {
    pub stmt: usize,
    pub verb: String,
    /// The path as far as the text tells.
    pub path: Option<Value>,
    /// Where it is copied or moved to.
    pub to: Option<Value>,
    /// What stands in place of a path: "the file open in $OUT (parameter 1)".
    pub place: String,
    /// overwrites, makes the folders ...
    pub words: Vec<String>,
    pub detail: Vec<String>,
    /// The row is what a called function does with an argument.
    pub via: Option<u32>,
    /// What the called functions do with it.
    pub does: Vec<Use>,
    /// The argument the called function got, when `path` is a path that
    /// function makes from it.
    pub arg: Option<Value>,
    /// The other arguments of the call that stand in the paths of `does`.
    pub others: Vec<Value>,
    /// A file that is read or written by its name, without a handle.
    pub by_name: bool,
    /// The variable that holds the handle.
    pub handle: String,
    /// The handle is this parameter of the function.
    pub param: Option<usize>,
    pub writes: Vec<u32>,
    pub reads: Vec<u32>,
    pub closed: Vec<u32>,
    /// Calls that get the handle: (line, function).
    pub handed: Vec<(u32, u32)>,
    /// Changes of the XML document saved into it: (line, call).
    pub xml: Vec<(u32, String)>,
}

/// One line written into a text file, one setting read or written.
#[derive(Clone, Debug)]
pub struct TextRow {
    pub stmt: usize,
    /// The row of FILES it goes into.
    pub file: Option<usize>,
    /// "line", "ini write", "registry read" ...
    pub what: String,
    /// The text as far as the source tells.
    pub text: String,
}

/// One change of a global.
#[derive(Clone, Debug)]
pub struct GlobalRow {
    pub stmt: usize,
    pub var: u32,
    /// The change as written.
    pub how: String,
}

/// One change on the screen.
#[derive(Clone, Debug, Default)]
pub struct ScreenRow {
    pub stmt: usize,
    pub verb: String,
    /// The window or control, as written.
    pub target: String,
    /// What is known about it: kind, text, where it is made.
    pub about: String,
    pub rest: String,
    /// A text the user can see.
    pub text: Option<Value>,
    pub via: Option<u32>,
    /// What the called function does with it.
    pub does: Vec<Use>,
    /// The target is this parameter of the function.
    pub param: Option<usize>,
    /// The lines that draw through a surface made on it.
    pub lines: Vec<u32>,
}

#[derive(Clone, Debug, Default)]
pub struct Screen {
    pub rows: Vec<ScreenRow>,
    /// Controls made, by kind.
    pub made: BTreeMap<String, usize>,
    /// First and last line that make a control.
    pub made_lines: Option<(u32, u32)>,
    /// The texts of the controls made: (statement, kind, text).
    pub made_texts: Vec<(usize, String, Value)>,
    /// Calls that only style a control or a window.
    pub styling: usize,
    /// Calls that show nothing by themselves (BeginUpdate ...).
    pub quiet: usize,
}

/// One message or question.
#[derive(Clone, Debug)]
pub struct AskRow {
    pub stmt: usize,
    /// "asks" when the answer is used, "says" when not.
    pub verb: &'static str,
    /// The call that shows it.
    pub call: String,
    /// What each text is, and the text.
    pub texts: Vec<(String, Value)>,
    /// What happens with the answer, in words.
    pub used: Vec<String>,
    pub via: Option<u32>,
}

#[derive(Clone, Debug)]
pub struct OtherRow {
    pub stmt: usize,
    pub what: String,
}

/// A call of a function of the program itself.
#[derive(Clone, Debug)]
pub struct CallRow {
    pub stmt: usize,
    pub callee: u32,
    /// The line of the innermost condition or loop around it, and whether
    /// that is a loop.
    pub under: Option<(usize, bool)>,
    /// It stands after the `Then` of a one-line `If`.
    pub inline: bool,
    /// It stands behind an `And` or an `Or`.
    pub after: Option<&'static str>,
    /// A line above that may leave the function first.
    pub leaves: Option<usize>,
}

/// One thing a function does with one of its parameters, in a line of its
/// own or of a function it hands the parameter on to.
#[derive(Clone, Debug)]
pub struct Use {
    pub param: usize,
    pub block: Block,
    pub verb: String,
    pub line: u32,
    /// The function that line stands in.
    pub func: u32,
    /// The path, when it is more than the parameter alone.
    pub path: Option<Value>,
    /// The other end of a copy or a move, and whether the parameter is the
    /// end the file goes to.
    pub other: Option<(bool, Value)>,
    pub words: Vec<String>,
    /// "47 writes, 55057-55105"
    pub note: String,
    /// The conditions around that line in its function, outermost first.
    pub cond: String,
    /// The parameter is an open file.
    pub handle: bool,
}

/// A function that shows its caller's text in a window of its own and
/// waits for the user.
#[derive(Clone, Debug, Default)]
pub struct Dialog {
    /// The parameters that are shown: (number, what it is).
    pub texts: Vec<(usize, String)>,
    /// How it shows them: "MsgBox", "a window of its own".
    pub how: String,
    /// What it gives back: (value, where: line and the condition around).
    pub gives: Vec<(String, Vec<String>)>,
}

/// All that one function does.
#[derive(Clone, Debug, Default)]
pub struct Effects {
    pub func: u32,
    pub files: Vec<FileRow>,
    pub texts: Vec<TextRow>,
    pub globals: Vec<GlobalRow>,
    /// Globals that take a window or a control made here.
    pub holders: Vec<u32>,
    /// Globals it changes that no other function reads.
    pub unread: Vec<u32>,
    pub screen: Screen,
    pub asks: Vec<AskRow>,
    pub other: Vec<OtherRow>,
    pub calls: Vec<CallRow>,
}

impl Effects {
    /// How many rows each block has, in the order of `BLOCKS`. With
    /// `own_only` the FILES and SCREEN rows that say what a called function
    /// of the program does with an argument are left out: that function
    /// counts them itself. A question asked through a function of the
    /// program counts where it is asked: the function that shows it has
    /// rows for its window, not for the question.
    pub fn counts(&self, m: &Model, own_only: bool) -> [usize; 6] {
        let keep = |via: Option<u32>| !own_only || via.is_none_or(|g| !m.ix.is_own(g));
        [
            self.files.iter().filter(|r| keep(r.via)).count(),
            self.texts.len(),
            self.globals.len(),
            self.screen.rows.iter().filter(|r| keep(r.via)).count()
                + self.screen.made.values().sum::<usize>(),
            self.asks.len(),
            self.other.len(),
        ]
    }
}

// ------------------------------------------------------------ the model

/// What a function does with its parameters, by (function, how many calls
/// deep it was followed).
type UseMap = HashMap<(u32, u8), Rc<Vec<Use>>>;

/// The whole original, read for what its functions do.
pub struct Model<'a> {
    pub ix: &'a Index,
    pub fx: &'a Facts,
    pub w: World<'a>,
    made: Vec<Made>,
    made_by_var: HashMap<u32, Vec<usize>>,
    made_at: HashMap<usize, usize>,
    /// What each function can get to, itself or through what it calls.
    reach: Vec<u8>,
    /// Library functions that save the open XML document.
    savers: HashSet<u32>,
    /// Functions that make exactly one control and give it back.
    one_maker: HashSet<u32>,
    /// The functions of the program each function calls, each once, in the
    /// order of the calls.
    callees: Vec<Vec<u32>>,
    /// The globals in which the library keeps the name of the open XML
    /// file: what `_XMLFILEOPEN` writes its first parameter into.
    keepers: Vec<u32>,
    /// Functions after which another XML document can be open than before:
    /// they open one and do not open the former one again on every way out.
    leaves_doc: Vec<bool>,
    full: RefCell<HashMap<u32, Rc<Effects>>>,
    direct: RefCell<HashMap<u32, Rc<Effects>>>,
    part: RefCell<HashMap<(u32, u8), Rc<Effects>>>,
    uses: RefCell<UseMap>,
    dialogs: RefCell<HashMap<u32, Option<Rc<Dialog>>>>,
    toks: RefCell<HashMap<Option<u32>, Rc<Vec<CallTok>>>>,
    doc_changes: RefCell<HashMap<u32, usize>>,
}

/// Which blocks a build fills in.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Want {
    /// Files and screen: enough to tell what is done with a parameter.
    Roles,
    All,
}

impl<'a> Model<'a> {
    pub fn new(ix: &'a Index, fx: &'a Facts) -> Model<'a> {
        let w = World::new(ix, fx);
        let made = made(ix);
        let mut made_by_var: HashMap<u32, Vec<usize>> = HashMap::new();
        let mut made_at = HashMap::new();
        for (k, m) in made.iter().enumerate() {
            made_at.insert(m.stmt, k);
            let name = m.name.split('[').next().unwrap_or("");
            if let Some(v) = ix.find_var(name) {
                made_by_var.entry(v).or_default().push(k);
            }
        }
        // What each function does itself.
        let mut reach = vec![0u8; ix.funcs.len()];
        let mut creations = vec![0u32; ix.funcs.len()];
        for st in &ix.stmts {
            let Some(f) = st.func else {
                continue;
            };
            for i in 0..st.toks.len().saturating_sub(1) {
                if st.toks[i].k != K::Ident || !st.is_op(i + 1, "(") {
                    continue;
                }
                let t = st.t(i);
                let is = |w: &str| t.eq_ignore_ascii_case(w);
                let bit = if i > 0 && st.is_op(i - 1, ".") {
                    if is("save") {
                        SAVES_DOC
                    } else if is("load") || is("loadXML") {
                        OPENS_DOC
                    } else {
                        0
                    }
                } else if t.len() > 13 && t[..13].eq_ignore_ascii_case("GUICtrlCreate") {
                    creations[f as usize] += 1;
                    MAKES_CTRL
                } else if is("GUICreate") {
                    MAKES_WIN
                } else if is("GUISwitch") || is("GUIDelete") {
                    SETS_WIN
                } else {
                    0
                };
                reach[f as usize] |= bit;
            }
        }
        for name in DOC_MAKERS {
            if let Some(f) = ix.find_func(name) {
                reach[f as usize] |= OPENS_DOC;
            }
        }
        // A function that makes one control, calls nothing that makes
        // another, and gives that control back: after a call of it "the
        // control made last" is the one it gave back.
        let mut calls_maker = vec![false; ix.funcs.len()];
        let mut callees: Vec<Vec<u32>> = vec![Vec::new(); ix.funcs.len()];
        for c in &ix.calls {
            if c.kind != CallKind::Call {
                continue;
            }
            let Some(g) = c.caller else {
                continue;
            };
            if reach[c.callee as usize] & MAKES_CTRL != 0 {
                calls_maker[g as usize] = true;
            }
            if ix.is_own(c.callee) && !callees[g as usize].contains(&c.callee) {
                callees[g as usize].push(c.callee);
            }
        }
        let one_maker: HashSet<u32> = ix
            .makers
            .keys()
            .copied()
            .filter(|&f| creations[f as usize] == 1 && !calls_maker[f as usize])
            .collect();
        // What it can get to through the functions it calls.
        loop {
            let mut changed = false;
            for c in &ix.calls {
                if c.kind != CallKind::Call {
                    continue;
                }
                let Some(g) = c.caller else {
                    continue;
                };
                let add = reach[c.callee as usize] & !reach[g as usize];
                if add != 0 {
                    reach[g as usize] |= add;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        let savers = (0..ix.funcs.len() as u32)
            .filter(|&f| !ix.is_own(f) && reach[f as usize] & SAVES_DOC != 0)
            .collect();
        let mut m = Model {
            ix,
            fx,
            w,
            made,
            made_by_var,
            made_at,
            reach,
            savers,
            one_maker,
            callees,
            keepers: Vec::new(),
            leaves_doc: Vec::new(),
            full: RefCell::new(HashMap::new()),
            direct: RefCell::new(HashMap::new()),
            part: RefCell::new(HashMap::new()),
            uses: RefCell::new(HashMap::new()),
            dialogs: RefCell::new(HashMap::new()),
            toks: RefCell::new(HashMap::new()),
            doc_changes: RefCell::new(HashMap::new()),
        };
        m.keepers = m.find_keepers();
        m.leaves_doc = m.find_leaves_doc();
        m
    }

    fn name(&self, f: u32) -> &str {
        &self.ix.funcs[f as usize].name
    }

    fn line(&self, stmt: usize) -> u32 {
        self.ix.stmts[stmt].line
    }

    /// The functions called in one statement.
    fn call_toks_of(&self, si: usize) -> Vec<u32> {
        let st = &self.ix.stmts[si];
        (0..st.toks.len().saturating_sub(1))
            .filter(|&i| {
                st.toks[i].k == K::Ident && st.is_op(i + 1, "(") && !(i > 0 && st.is_op(i - 1, "."))
            })
            .filter_map(|i| self.ix.find_func(st.t(i)))
            .collect()
    }

    /// Does the function itself write one of the globals that keep the
    /// name of the open XML file?
    fn sets_keeper(&self, g: u32) -> bool {
        let ix = self.ix;
        let (a, b) = ix.body(g);
        ix.stmts[a..b].iter().any(|st| {
            writes_of(st).iter().any(|&(p, _)| {
                ix.find_var(st.t(p))
                    .is_some_and(|v| self.keepers.contains(&v))
            })
        })
    }

    /// The globals `_XMLFILEOPEN` writes the name of the file into.
    fn find_keepers(&self) -> Vec<u32> {
        let ix = self.ix;
        let Some(f) = ix.find_func("_XMLFILEOPEN") else {
            return Vec::new();
        };
        let Some(p0) = self.fx.params[f as usize].first() else {
            return Vec::new();
        };
        let (a, b) = ix.body(f);
        let mut out = Vec::new();
        for st in &ix.stmts[a..b] {
            if st.toks.len() == 3
                && st.toks[0].k == K::Var
                && st.is_op(1, "=")
                && st.toks[2].k == K::Var
                && st.t(2)[1..].eq_ignore_ascii_case(&p0.name)
                && let Some(v) = ix.find_var(st.t(0))
                && ix.globals.contains(&v)
            {
                out.push(v);
            }
        }
        out
    }

    /// Which functions can leave another XML document open than the one
    /// that was open when they were called.
    fn find_leaves_doc(&self) -> Vec<bool> {
        let ix = self.ix;
        let n = ix.funcs.len();
        // In the library, every function that loads a document leaves it
        // open. A function of the program does unless it is shown below
        // that it puts the former one back.
        let mut leaves: Vec<bool> = (0..n)
            .map(|f| !ix.is_own(f as u32) && self.reach[f] & OPENS_DOC != 0)
            .collect();
        loop {
            let mut changed = false;
            for f in 0..n as u32 {
                if ix.is_own(f)
                    && !leaves[f as usize]
                    && self.reach[f as usize] & OPENS_DOC != 0
                    && self.leaves_open(f, &leaves)
                {
                    leaves[f as usize] = true;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        leaves
    }

    /// Is the argument of this `_XMLFILEOPEN` call a variable of the
    /// function that holds the name of the file that was open when the
    /// function began: its one value is a keeper global, taken before
    /// the statement `first`?
    fn reopens_former(&self, sc: &Scope, c: &CallTok, first: usize) -> bool {
        let ix = self.ix;
        let st = &ix.stmts[c.stmt];
        let [(a, b)] = arg_ranges(st, c.at)[..] else {
            return false;
        };
        if a + 1 != b || st.toks[a].k != K::Var {
            return false;
        }
        let Some(var) = ix.find_var(st.t(a)) else {
            return false;
        };
        if !self.w.is_local(sc, var, st.line) {
            return false;
        }
        let ws = self.w.local_writes(sc, var);
        let [w] = &ws[..] else {
            return false;
        };
        let Some((x, y)) = w.expr else {
            return false;
        };
        let ws_st = &ix.stmts[w.stmt];
        w.stmt < first
            && !w.inline
            && x + 1 == y
            && ws_st.toks[x].k == K::Var
            && ix
                .find_var(ws_st.t(x))
                .is_some_and(|v| self.keepers.contains(&v))
    }

    fn leaves_open(&self, f: u32, leaves: &[bool]) -> bool {
        let ix = self.ix;
        let sc = self.w.scope(Some(f));
        let calls = self.call_toks(&sc);
        let opening: Vec<&CallTok> = calls
            .iter()
            .filter(|c| match c.func {
                Some(g) => leaves[g as usize],
                None => c.method && matches!(c.up.as_str(), "LOAD" | "LOADXML"),
            })
            .collect();
        let Some(first) = opening.first().map(|c| c.stmt) else {
            return false;
        };
        // (where, and whether it opens the former file again)
        let events: Vec<(Event, bool)> = opening
            .iter()
            .map(|c| {
                let again = c.up == "_XMLFILEOPEN" && self.reopens_former(&sc, c, first);
                (
                    Event {
                        stmt: c.stmt,
                        inline: c.inline,
                    },
                    again,
                )
            })
            .collect();
        let plain: Vec<Event> = events.iter().map(|e| e.0).collect();
        // Every way out has to come after a line that opens the former
        // file again, or before any line that opens one.
        let mut exits: Vec<usize> = (sc.a..sc.b)
            .filter(|&si| return_at(&ix.stmts[si]).is_some())
            .collect();
        exits.push(sc.b);
        for x in exits {
            if let Some(k) = events.iter().rposition(|e| e.0.stmt == x) {
                if !events[k].1 {
                    return true;
                }
                continue;
            }
            match sc.arms.reaching(&plain, x) {
                Reached::Nothing => {}
                Reached::One(k) if events[k].1 => {}
                _ => return true,
            }
        }
        false
    }

    /// The calls in the statements of a function, in order.
    fn call_toks(&self, sc: &Scope) -> Rc<Vec<CallTok>> {
        if let Some(c) = self.toks.borrow().get(&sc.func) {
            return c.clone();
        }
        let ix = self.ix;
        let mut out = Vec::new();
        for si in sc.a..sc.b {
            let st = &ix.stmts[si];
            let then = then_at(st);
            for i in 0..st.toks.len().saturating_sub(1) {
                if st.toks[i].k != K::Ident || !st.is_op(i + 1, "(") {
                    continue;
                }
                let method = i > 0 && st.is_op(i - 1, ".");
                let up = st.t(i).to_ascii_uppercase();
                let func = if method {
                    None
                } else {
                    ix.func_by_name.get(&up).copied()
                };
                out.push(CallTok {
                    stmt: si,
                    at: i,
                    up,
                    func,
                    method,
                    inline: then.is_some_and(|t| i > t),
                    after: behind(st, i),
                });
            }
        }
        let out = Rc::new(out);
        self.toks.borrow_mut().insert(sc.func, out.clone());
        out
    }

    /// How many lines of a function of the program change the XML document
    /// that is open when it is called: its own, and the calls of functions
    /// of the program that do.
    fn changes_doc(&self, g: u32) -> usize {
        if let Some(&n) = self.doc_changes.borrow().get(&g) {
            return n;
        }
        // While it is looked at it is none: a function that calls itself.
        self.doc_changes.borrow_mut().insert(g, 0);
        let n = self
            .direct(g)
            .files
            .iter()
            .filter(|r| r.place == OPEN_AT_CALL)
            .map(|r| r.xml.len())
            .sum();
        self.doc_changes.borrow_mut().insert(g, n);
        n
    }

    /// What a function does itself, without what is known about the
    /// functions it calls.
    fn direct(&self, f: u32) -> Rc<Effects> {
        if let Some(e) = self.direct.borrow().get(&f) {
            return e.clone();
        }
        let e = Rc::new(self.build(f, 0, Want::All));
        self.direct.borrow_mut().insert(f, e.clone());
        e
    }

    /// What a function does: itself, and through the arguments it hands
    /// to the functions it calls.
    pub fn effects(&self, f: u32) -> Rc<Effects> {
        if let Some(e) = self.full.borrow().get(&f) {
            return e.clone();
        }
        let e = Rc::new(self.build(f, LEVELS, Want::All));
        self.full.borrow_mut().insert(f, e.clone());
        e
    }

    /// The files and the screen rows of a function, with what the
    /// functions it calls do with their arguments `level` calls deep.
    fn part(&self, f: u32, level: u8) -> Rc<Effects> {
        if let Some(e) = self.part.borrow().get(&(f, level)) {
            return e.clone();
        }
        let e = Rc::new(self.build(f, level, Want::Roles));
        self.part.borrow_mut().insert((f, level), e.clone());
        e
    }

    fn build(&self, f: u32, level: u8, want: Want) -> Effects {
        let sc = self.w.scope(Some(f));
        let calls = self.call_toks(&sc);
        let mut e = Effects {
            func: f,
            ..Effects::default()
        };
        let mut fb = FileBuild {
            m: self,
            sc: &sc,
            level,
            rows: Vec::new(),
            texts: Vec::new(),
            open_at: HashMap::new(),
            loose: HashMap::new(),
            docs: Vec::new(),
            neutral: Vec::new(),
        };
        fb.opens(&calls);
        fb.rest(&calls);
        if want == Want::All {
            fb.looks_for(&calls);
        }
        e.files = fb.rows;
        e.texts = fb.texts;
        self.screen(&sc, &calls, level, &mut e);
        if want == Want::Roles {
            return e;
        }
        self.globals(&sc, &calls, &mut e);
        self.asks(&sc, &calls, level, &mut e);
        self.other(&sc, &calls, &mut e);
        for c in calls.iter() {
            if let Some(g) = c.func
                && self.ix.is_own(g)
            {
                e.calls.push(CallRow {
                    stmt: c.stmt,
                    callee: g,
                    under: sc.arms.under(c.stmt),
                    inline: c.inline,
                    after: c.after,
                    leaves: sc.arms.leaves_before(self.ix, c.stmt),
                });
            }
        }
        e
    }

    /// A value of function `g` as it reads outside `g`: a hole that names
    /// a variable of `g` which is no parameter says where it is from.
    fn outside(&self, g: u32, v: &Value) -> Value {
        let ix = self.ix;
        let params = &self.fx.params[g as usize];
        let line = ix.funcs[g as usize].end;
        let foreign = |name: &str| -> bool {
            let bare = &name[1..];
            if params.iter().any(|p| p.name.eq_ignore_ascii_case(bare)) {
                return false;
            }
            match ix.find_var(name) {
                Some(v) => !ix.globals.contains(&v) || ix.is_local_at(Some(g), v, line),
                None => true,
            }
        };
        v.subst(&|h: &str| {
            if h.contains(" [in ") || !h.contains('$') {
                return None;
            }
            // Every `$NAME` in the hole.
            let b = h.as_bytes();
            let mut i = 0;
            let mut any = false;
            while i < b.len() {
                if b[i] == b'$' {
                    let s = i;
                    i += 1;
                    while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                        i += 1;
                    }
                    any |= foreign(&h[s..i]);
                } else {
                    i += 1;
                }
            }
            any.then(|| Value {
                pieces: vec![Piece::Hole(format!("{h} [in {}]", self.name(g)))],
                from: Vec::new(),
            })
        })
    }

    /// A use of a parameter of `g`, as it reads at a call of `g` with
    /// these argument values: its paths are written with the arguments.
    fn lift(&self, u: &Use, g: u32, vals: &[Option<Value>]) -> Use {
        let params = &self.fx.params[g as usize];
        let put = |h: &str| -> Option<Value> {
            let name = hole_var(h);
            let bare = name.strip_prefix('$')?;
            let p = params
                .iter()
                .position(|p| p.name.eq_ignore_ascii_case(bare))?;
            let open = || Value {
                pieces: vec![Piece::Hole(format!("{name} [in {}]", self.name(g)))],
                from: Vec::new(),
            };
            let given = vals.get(p).cloned().flatten();
            let word_default = given.as_ref().is_some_and(
                |v| matches!(&v.pieces[..], [Piece::Hole(w)] if w.eq_ignore_ascii_case("Default")),
            );
            let mut v = match given {
                Some(v) if !word_default => v,
                // The word `Default`: what the function puts in its place.
                Some(v) => {
                    let gsc = self.w.scope(Some(g));
                    let fill = self
                        .ix
                        .find_var(name)
                        .and_then(|var| self.w.default_fill(&gsc, var));
                    match fill {
                        Some((si, a, b)) => self.outside(g, &self.w.value(&gsc, si, a, b, false)),
                        None => v,
                    }
                }
                // Not given: the default of the `Func` line.
                None => {
                    let (fs, defaults) = self.defaults(g);
                    match defaults.get(p).copied().flatten() {
                        Some((a, b)) => {
                            let top = self.w.scope(None);
                            let d = self.w.value(&top, fs, a, b, false);
                            if d.has_text() { d } else { open() }
                        }
                        None => open(),
                    }
                }
            };
            // "[changed at 12]": the function changes what it got.
            let mark = h[name.len()..].trim().trim_matches(['[', ']']);
            if !mark.is_empty() {
                v.pieces
                    .push(Piece::Hole(format!("{mark} in {}", self.name(g))));
            }
            Some(v)
        };
        // A folder handed in with its `\` and a name put behind it with
        // another: one `\` in the path that comes out.
        let tidy = |mut v: Value| -> Value {
            let mut first = true;
            for p in &mut v.pieces {
                if let Piece::Text { text, .. } = p {
                    let keep = if first && text.starts_with("\\\\") {
                        2
                    } else {
                        0
                    };
                    let (head, tail) = text.split_at(keep);
                    let mut t = tail.to_string();
                    while t.contains("\\\\") {
                        t = t.replace("\\\\", "\\");
                    }
                    *text = format!("{head}{t}");
                }
                first = false;
            }
            v
        };
        let mut out = u.clone();
        out.path = u.path.as_ref().map(|v| tidy(v.subst(&put)));
        out.other = u.other.as_ref().map(|(to, v)| (*to, tidy(v.subst(&put))));
        out
    }

    /// One use in words: "copy 36173 to <path>.old [overwrites]".
    fn use_text(&self, u: &Use, callee: u32) -> String {
        let mut s = format!("{} {}", u.verb, u.line);
        if u.func != callee {
            let _ = write!(s, " in {}", self.name(u.func));
        }
        if !u.note.is_empty() {
            let _ = write!(s, " ({})", u.note);
        }
        if let Some(p) = &u.path {
            let _ = write!(s, " of {}", p.as_path());
        }
        match &u.other {
            Some((false, v)) => {
                let _ = write!(s, " to {}", v.as_path());
            }
            Some((true, v)) => {
                let _ = write!(s, " from {}", v.as_path());
            }
            None => {}
        }
        if !u.words.is_empty() {
            let _ = write!(s, " [{}]", u.words.join(", "));
        }
        if !u.cond.is_empty() {
            let _ = write!(s, "   under {}", u.cond);
        }
        s
    }

    /// What a function does with each of its parameters: the file calls
    /// that take it as a path or a handle, the screen calls that take it as
    /// their window or control; in its own lines and, `level` calls deep,
    /// in the functions it hands the parameter on to.
    fn uses(&self, g: u32, level: u8) -> Rc<Vec<Use>> {
        if let Some(u) = self.uses.borrow().get(&(g, level)) {
            return u.clone();
        }
        let e = self.part(g, level);
        let params = &self.fx.params[g as usize];
        let which = |hole: &str| {
            hole_var(hole)
                .strip_prefix('$')
                .and_then(|h| params.iter().position(|p| p.name.eq_ignore_ascii_case(h)))
        };
        // The parameters a value names, each once.
        let named = |v: &Value| -> Vec<usize> {
            let mut ps: Vec<usize> = v.holes().filter_map(which).collect();
            ps.sort_unstable();
            ps.dedup();
            ps
        };
        // The path of a use, left out when it is the parameter alone.
        let shown = |v: &Value, p: usize| -> Option<Value> {
            let alone = v.pieces.len() == 1
                && v.holes()
                    .next()
                    .is_some_and(|h| !h.contains(' ') && which(h) == Some(p));
            (!alone).then(|| self.outside(g, v))
        };
        let mut out: Vec<(usize, Use)> = Vec::new();
        let sc = self.w.scope(Some(g));
        let blank = |param: usize, block: Block, verb: &str, stmt: usize| Use {
            param,
            block,
            verb: verb.to_string(),
            line: self.line(stmt),
            func: g,
            path: None,
            other: None,
            words: Vec::new(),
            note: String::new(),
            cond: self.conditions(&sc, stmt),
            handle: false,
        };
        for r in &e.files {
            if let Some(p) = r.param {
                for (verb, lines, word) in [
                    ("write", &r.writes, "write"),
                    ("read", &r.reads, "read"),
                    ("close", &r.closed, "close"),
                ] {
                    if let Some(&first) = lines.first() {
                        let mut u = blank(p, Block::Files, verb, r.stmt);
                        u.line = first;
                        u.cond = String::new();
                        u.handle = true;
                        if lines.len() > 1 {
                            u.note = format!("{}, {}", count(lines.len(), word), span(lines));
                        }
                        out.push((r.stmt, u));
                    }
                }
                for d in &r.does {
                    let mut u = d.clone();
                    u.param = p;
                    out.push((r.stmt, u));
                }
                continue;
            }
            if r.via.is_some() {
                // What a called function does with a path made from a
                // parameter.
                let Some(path) = r.arg.as_ref().or(r.path.as_ref()) else {
                    continue;
                };
                let mut ps = named(path);
                for v in &r.others {
                    ps.extend(named(v));
                }
                ps.sort_unstable();
                ps.dedup();
                for p in ps {
                    for d in &r.does {
                        let mut u = d.clone();
                        u.param = p;
                        u.path = match &d.path {
                            Some(v) => Some(self.outside(g, v)),
                            None => shown(path, p),
                        };
                        u.other = d.other.as_ref().map(|(to, v)| (*to, self.outside(g, v)));
                        out.push((r.stmt, u));
                    }
                }
                continue;
            }
            let Some(path) = &r.path else {
                continue;
            };
            let from = named(path);
            for &p in &from {
                let mut u = blank(p, Block::Files, &r.verb, r.stmt);
                u.path = shown(path, p);
                u.other = r.to.as_ref().map(|t| (false, self.outside(g, t)));
                u.words = r.words.clone();
                if r.writes.len() > 1 {
                    u.note = format!("{}, {}", count(r.writes.len(), "write"), span(&r.writes));
                }
                // An XML file that is opened and changed is written.
                if !r.xml.is_empty() {
                    let lines: Vec<u32> = r.xml.iter().map(|x| x.0).collect();
                    u.verb = "write".to_string();
                    u.note = format!(
                        "opened as XML, {} saved into it, {}",
                        count(lines.len(), "change"),
                        span(&lines)
                    );
                }
                out.push((r.stmt, u));
            }
            if let Some(to) = &r.to {
                for p in named(to) {
                    if from.contains(&p) {
                        continue;
                    }
                    let mut u = blank(p, Block::Files, &r.verb, r.stmt);
                    u.path = shown(to, p);
                    u.other = Some((true, self.outside(g, path)));
                    u.words = r.words.clone();
                    out.push((r.stmt, u));
                }
            }
        }
        for r in &e.screen.rows {
            let Some(p) = r.param else {
                continue;
            };
            if r.via.is_some() {
                for d in &r.does {
                    let mut u = d.clone();
                    u.param = p;
                    out.push((r.stmt, u));
                }
            } else {
                out.push((r.stmt, blank(p, Block::Screen, &r.verb, r.stmt)));
            }
        }
        out.sort_by_key(|x| x.0);
        let mut uses: Vec<Use> = Vec::new();
        for (_, u) in out {
            let same = |x: &Use| {
                x.param == u.param
                    && x.line == u.line
                    && x.verb == u.verb
                    && x.func == u.func
                    && x.path == u.path
            };
            if !uses.iter().any(same) {
                uses.push(u);
            }
        }
        let uses = Rc::new(uses);
        self.uses.borrow_mut().insert((g, level), uses.clone());
        uses
    }

    /// The uses of the parameters of `g` at one call of it: by parameter,
    /// written with the arguments of the call.
    fn uses_at(
        &self,
        sc: &Scope,
        c: &CallTok,
        g: u32,
        level: u8,
        block: Block,
    ) -> (Vec<Option<Value>>, BTreeMap<usize, Vec<Use>>) {
        let mut by: BTreeMap<usize, Vec<Use>> = BTreeMap::new();
        if level == 0 {
            return (Vec::new(), by);
        }
        let uses = self.uses(g, level - 1);
        if !uses.iter().any(|u| u.block == block) {
            return (Vec::new(), by);
        }
        let st = &self.ix.stmts[c.stmt];
        let args = arg_ranges(st, c.at);
        let vals: Vec<Option<Value>> = (0..self.fx.params[g as usize].len())
            .map(|i| {
                args.get(i)
                    .map(|&(a, b)| self.w.value(sc, c.stmt, a, b, false))
            })
            .collect();
        for u in uses.iter().filter(|u| u.block == block) {
            if args.get(u.param).is_some() {
                by.entry(u.param).or_default().push(self.lift(u, g, &vals));
            }
        }
        (vals, by)
    }

    /// The token of the variable when the call at `at` is all that the
    /// statement gives it: `$X = NAME(..)`, `Local $X = NAME(..)`.
    fn taken_by(&self, st: &Stmt, at: usize) -> Option<usize> {
        for (p, decl) in writes_of(st) {
            let j = skip_index(st, p + 1);
            let end = if decl == Decl::None {
                st.toks.len()
            } else {
                item_end(st, j)
            };
            if st.is_op(j, "=") {
                let (x, y) = strip_brackets(st, j + 1, end);
                if x == at && closing(st, at + 1) == Some(y.wrapping_sub(1)) {
                    return Some(p);
                }
            }
        }
        None
    }

    /// Which parameter of the function a bare variable token is, when no
    /// line above gives it another value.
    fn param_at(&self, sc: &Scope, si: usize, tok: usize) -> Option<usize> {
        let st = &self.ix.stmts[si];
        let f = sc.func?;
        if st.toks[tok].k != K::Var {
            return None;
        }
        let name = &st.t(tok)[1..];
        let p = self.fx.params[f as usize]
            .iter()
            .position(|p| p.name.eq_ignore_ascii_case(name))?;
        let var = self.ix.find_var(name)?;
        match self.w.local_value(sc, var, si).0 {
            Reached::Nothing => Some(p),
            _ => None,
        }
    }

    // ---------------------------------------------------------- globals

    fn globals(&self, sc: &Scope, calls: &[CallTok], e: &mut Effects) {
        let ix = self.ix;
        let mut rows: Vec<GlobalRow> = Vec::new();
        let is_global =
            |st: &Stmt, v: u32| ix.globals.contains(&v) && !ix.is_local_at(st.func, v, st.line);
        for si in sc.a..sc.b {
            let st = &ix.stmts[si];
            let n = st.toks.len();
            for (p, decl) in writes_of(st) {
                let Some(v) = ix.find_var(st.t(p)) else {
                    continue;
                };
                if decl == Decl::Local || !is_global(st, v) {
                    continue;
                }
                let j = skip_index(st, p + 1);
                let valued = j < n && st.toks[j].k == K::Op && ASSIGN_OPS.contains(&st.t(j));
                let sized = decl != Decl::None && j != p + 1;
                let is_for = p > 0 && st.is(p - 1, K::Ident, "FOR");
                if !(valued || sized || is_for) {
                    // `Global $X` in a function: named, not changed.
                    continue;
                }
                let end = if decl == Decl::None || is_for {
                    n
                } else {
                    item_end(st, j)
                };
                if self.made_at.contains_key(&si) && !e.holders.contains(&v) {
                    e.holders.push(v);
                }
                rows.push(GlobalRow {
                    stmt: si,
                    var: v,
                    how: text_of(st, p, end).to_string(),
                });
            }
            // `$OBJ.name = value`: the object a global holds is changed.
            let from = then_at(st).map_or(0, |t| t + 1);
            if from < n && st.toks[from].k == K::Var && st.is_op(from + 1, ".") {
                let mut j = from + 1;
                while st.is_op(j, ".") && j + 1 < n && st.toks[j + 1].k == K::Ident {
                    j += 2;
                }
                let j = skip_index(st, j);
                if j < n
                    && st.toks[j].k == K::Op
                    && ASSIGN_OPS.contains(&st.t(j))
                    && let Some(v) = ix.find_var(st.t(from))
                    && is_global(st, v)
                {
                    rows.push(GlobalRow {
                        stmt: si,
                        var: v,
                        how: text_of(st, from, n).to_string(),
                    });
                }
            }
        }
        // Through a `ByRef` parameter the called function writes.
        let all = &self.fx.calls;
        let from = all.partition_point(|c| (c.stmt as usize) < sc.a);
        for c in all[from..].iter().take_while(|c| (c.stmt as usize) < sc.b) {
            let st = &ix.stmts[c.stmt as usize];
            for (j, &v) in c.vars.iter().enumerate() {
                if v != u32::MAX && is_global(st, v) && self.fx.writes_param(c.callee, j).is_some()
                {
                    let (a, b) = (c.name_at as usize, st.toks.len());
                    let end = closing(st, a + 1).map_or(b, |x| x + 1);
                    rows.push(GlobalRow {
                        stmt: c.stmt as usize,
                        var: v,
                        how: format!(
                            "through ByRef parameter {} of {}",
                            j + 1,
                            text_of(st, a, end)
                        ),
                    });
                }
            }
        }
        // `$DICT.Add(..)`, `.Remove(..)`: what a global object holds.
        for c in calls {
            if !c.method || !MUTATORS.contains(&c.up.as_str()) || c.at < 2 {
                continue;
            }
            let st = &ix.stmts[c.stmt];
            if st.toks[c.at - 2].k == K::Var
                && let Some(v) = ix.find_var(st.t(c.at - 2))
                && is_global(st, v)
            {
                let end = closing(st, c.at + 1).map_or(st.toks.len(), |x| x + 1);
                rows.push(GlobalRow {
                    stmt: c.stmt,
                    var: v,
                    how: text_of(st, c.at - 2, end).to_string(),
                });
            }
        }
        rows.sort_by_key(|r| r.stmt);
        // Only the globals that another function reads.
        let mut read_elsewhere: HashMap<u32, bool> = HashMap::new();
        for r in &rows {
            read_elsewhere
                .entry(r.var)
                .or_insert_with(|| self.readers(r.var, sc.func).0 > 0);
        }
        for (&v, &read) in &read_elsewhere {
            if !read {
                e.unread.push(v);
            }
        }
        e.unread.sort_by_key(|&v| &ix.var_names[v as usize]);
        e.holders.retain(|v| read_elsewhere.get(v) == Some(&true));
        e.globals = rows
            .into_iter()
            .filter(|r| read_elsewhere[&r.var] && !e.holders.contains(&r.var))
            .collect();
    }

    /// In how many other places (functions, the top level) a global is
    /// read, and in how many lines.
    pub fn readers(&self, var: u32, but: Option<u32>) -> (usize, usize) {
        let mut places: Vec<Option<u32>> = Vec::new();
        let mut lines = 0;
        let mut last = 0;
        for r in self.w.refs_of(var) {
            if r.write || r.func == but || !self.ix.is_global_use(r) {
                continue;
            }
            if !places.contains(&r.func) {
                places.push(r.func);
            }
            if r.line != last {
                lines += 1;
                last = r.line;
            }
        }
        (places.len(), lines)
    }

    // ----------------------------------------------------------- screen

    /// What is known about the window or control a variable holds.
    fn about(&self, sc: &Scope, si: usize, tok: usize) -> String {
        let ix = self.ix;
        let st = &ix.stmts[si];
        if st.toks[tok].k != K::Var {
            return String::new();
        }
        let Some(var) = ix.find_var(st.t(tok)) else {
            return String::new();
        };
        let local = self.w.is_local(sc, var, st.line);
        let rows: Vec<&Made> = self
            .made_by_var
            .get(&var)
            .into_iter()
            .flatten()
            .map(|&k| &self.made[k])
            .filter(|m| !local || (sc.a..sc.b).contains(&m.stmt))
            .collect();
        let place = |m: &Made| {
            let line = ix.stmts[m.stmt].line;
            if (sc.a..sc.b).contains(&m.stmt) {
                format!("made {line} here")
            } else {
                format!("made {line} in {}", ix.func_name_at(line))
            }
        };
        match rows[..] {
            [] => {
                if local {
                    match self.param_at(sc, si, tok) {
                        Some(p) => format!("parameter {}", p + 1),
                        None => String::new(),
                    }
                } else {
                    match self.fx.global(var) {
                        Some(g) if g.dead() => {
                            let says = g.says();
                            let is = if says.starts_with("only") { "is " } else { "" };
                            format!("no control: this global {is}{says}")
                        }
                        _ => String::new(),
                    }
                }
            }
            [m] => {
                let text = if m.text.is_empty() {
                    String::new()
                } else {
                    format!(" {}", clip(&m.text, 40))
                };
                format!("{}{text}, {}", m.kind, place(m))
            }
            _ => {
                let mut kinds: Vec<&str> = rows.iter().map(|m| m.kind.as_str()).collect();
                kinds.dedup();
                let mut lines: Vec<String> = rows
                    .iter()
                    .take(4)
                    .map(|m| ix.stmts[m.stmt].line.to_string())
                    .collect();
                if rows.len() > 4 {
                    lines.push("..".to_string());
                }
                format!(
                    "{}, made in {} places: {}",
                    kinds.join(" / "),
                    rows.len(),
                    lines.join(" ")
                )
            }
        }
    }

    fn screen(&self, sc: &Scope, calls: &[CallTok], level: u8, e: &mut Effects) {
        let ix = self.ix;
        let mut s = Screen::default();
        // The controls made, and the windows made or switched to, in order:
        // what `-1` and a call without a window mean depends on them.
        struct Mk {
            ev: Event,
            /// "the Button made at 120 ($BTN)"; None: a called function
            /// makes controls (or windows) of its own.
            says: Option<String>,
            /// That function.
            by: Option<u32>,
        }
        let mut ctrls: Vec<Mk> = Vec::new();
        let mut wins: Vec<Mk> = Vec::new();
        for c in calls {
            if c.method {
                continue;
            }
            let st = &ix.stmts[c.stmt];
            let ev = Event {
                stmt: c.stmt,
                inline: c.inline,
            };
            let taken = || {
                self.taken_by(st, c.at).map_or(String::new(), |p| {
                    format!(" ({})", text_of(st, p, skip_index(st, p + 1)))
                })
            };
            if c.up.len() > 13 && c.up.starts_with("GUICTRLCREATE") {
                let kind = &st.t(c.at)[13..];
                ctrls.push(Mk {
                    ev,
                    says: Some(format!("the {kind} made at {}{}", st.line, taken())),
                    by: None,
                });
            } else if c.up == "GUICREATE" {
                wins.push(Mk {
                    ev,
                    says: Some(format!("the window made at {}{}", st.line, taken())),
                    by: None,
                });
            } else if c.up == "GUISWITCH" {
                let arg = arg_ranges(st, c.at)
                    .first()
                    .map_or("", |&(a, b)| text_of(st, a, b));
                wins.push(Mk {
                    ev,
                    says: Some(format!("{arg}, switched to at {}", st.line)),
                    by: None,
                });
            } else if let Some(g) = c.func {
                if self.one_maker.contains(&g) {
                    let kind = ix.makers.get(&g).map_or("control", |m| m.kind.as_str());
                    ctrls.push(Mk {
                        ev,
                        says: Some(format!("the {kind} made at {}{}", st.line, taken())),
                        by: None,
                    });
                } else if self.reach[g as usize] & MAKES_CTRL != 0 {
                    ctrls.push(Mk {
                        ev,
                        says: None,
                        by: Some(g),
                    });
                }
                if self.reach[g as usize] & (MAKES_WIN | SETS_WIN) != 0 {
                    wins.push(Mk {
                        ev,
                        says: None,
                        by: Some(g),
                    });
                }
            }
        }
        let which = |list: &[Mk], at: usize, what: &str| -> String {
            let events: Vec<Event> = list.iter().map(|m| m.ev).collect();
            match sc.arms.reaching(&events, at) {
                Reached::One(k) => match &list[k].says {
                    Some(s) => s.clone(),
                    None => format!(
                        "{what} of that moment: {} (called at {}) can make or switch to another",
                        list[k].by.map_or("a function", |g| self.name(g)),
                        ix.stmts[list[k].ev.stmt].line
                    ),
                },
                Reached::Nothing => format!("{what} that is there when this function is called"),
                Reached::Several => {
                    let lines: Vec<String> = list
                        .iter()
                        .take(6)
                        .map(|m| ix.stmts[m.ev.stmt].line.to_string())
                        .collect();
                    format!(
                        "{what} of that moment: set at {}{}, by the way taken",
                        lines.join(", "),
                        if list.len() > 6 { " .." } else { "" }
                    )
                }
            }
        };
        // The drawing surfaces made on a window: the statement that makes
        // one, with its row.
        let mut surfaces: HashMap<usize, usize> = HashMap::new();
        for c in calls {
            if c.method {
                continue;
            }
            let st = &ix.stmts[c.stmt];
            let args = arg_ranges(st, c.at);
            let arg = |i: usize| args.get(i).map_or("", |&(a, b)| text_of(st, a, b));
            let rest_from = |i: usize| {
                args.get(i).map_or(String::new(), |&(a, _)| {
                    text_of(st, a, args[args.len() - 1].1).to_string()
                })
            };
            // The window or control in the tokens `[a, b)`.
            let target_in = |a: usize, b: usize, what: &str, list: &[Mk]| {
                if signed_number(st, a, b) == Some(-1.0) {
                    return ("-1".to_string(), which(list, c.stmt, what), None);
                }
                // `GUICtrlGetHandle($X)` means the control `$X`.
                let (a, b) = if st.is(a, K::Ident, "GUICTRLGETHANDLE")
                    && closing(st, a + 1) == Some(b - 1)
                    && b > a + 3
                {
                    (a + 2, b - 1)
                } else {
                    (a, b)
                };
                let param = (a + 1 == b).then(|| self.param_at(sc, c.stmt, a)).flatten();
                (
                    text_of(st, a, b).to_string(),
                    self.about(sc, c.stmt, a),
                    param,
                )
            };
            // The window or control in argument `i`.
            let target = |i: usize, what: &str, list: &[Mk]| -> (String, String, Option<usize>) {
                match args.get(i) {
                    Some(&(a, b)) => target_in(a, b, what, list),
                    None => (String::new(), which(list, c.stmt, what), None),
                }
            };
            let text = |i: usize| {
                args.get(i)
                    .map(|&(a, b)| self.w.value(sc, c.stmt, a, b, true))
            };
            let mut row = ScreenRow {
                stmt: c.stmt,
                ..ScreenRow::default()
            };
            let up = c.up.as_str();
            let lib = c.func.is_some_and(|g| !ix.is_own(g));
            let made = |s: &mut Screen, kind: String| {
                *s.made.entry(kind).or_default() += 1;
                s.made_lines = Some(match s.made_lines {
                    None => (st.line, st.line),
                    Some((a, _)) => (a, st.line),
                });
            };
            if c.func.is_none() && up == "GUICREATE" {
                row.verb = "makes a window".to_string();
                row.target = self
                    .taken_by(st, c.at)
                    .map_or("(no variable takes it)".to_string(), |p| {
                        text_of(st, p, skip_index(st, p + 1)).to_string()
                    });
                row.text = text(0);
                row.rest = format!("size {} x {}", arg(1), arg(2));
            } else if c.func.is_none() && (up == "GUIDELETE" || up == "GUISETSTATE") {
                let (flag, win) = if up == "GUIDELETE" { (NONE, 0) } else { (0, 1) };
                row.verb = if up == "GUIDELETE" {
                    "deletes the window".to_string()
                } else {
                    match arg(flag).to_ascii_uppercase().as_str() {
                        "" | "@SW_SHOW" => "shows the window".to_string(),
                        "@SW_HIDE" => "hides the window".to_string(),
                        "@SW_ENABLE" => "enables the window".to_string(),
                        "@SW_DISABLE" => "disables the window".to_string(),
                        "@SW_LOCK" => "locks the window (no drawing)".to_string(),
                        "@SW_UNLOCK" => "unlocks the window".to_string(),
                        _ => format!("sets the window state {}", arg(flag)),
                    }
                };
                (row.target, row.about, row.param) = target(win, "the window", &wins);
            } else if c.func.is_none() && WINDOW_STYLING.contains(&up) {
                s.styling += 1;
                continue;
            } else if c.func.is_none() && up.len() > 13 && up.starts_with("GUICTRLCREATE") {
                let kind = &st.t(c.at)[13..];
                if kind.eq_ignore_ascii_case("ListViewItem") {
                    row.verb = "adds a list row".to_string();
                    (row.target, row.about, row.param) = target(1, "the list", &ctrls);
                    row.text = text(0);
                } else {
                    made(&mut s, kind.to_string());
                    if crate::au3::builtin_maker(st.t(c.at)).is_some_and(|m| m.text.is_some())
                        && let Some(v) = text(0)
                    {
                        s.made_texts.push((c.stmt, kind.to_string(), v));
                    }
                    continue;
                }
            } else if c.func.is_none() && up.len() > 10 && up.starts_with("GUICTRLSET") {
                let what = &up[10..];
                let last = args
                    .first()
                    .is_some_and(|&(a, b)| signed_number(st, a, b) == Some(-1.0));
                // The default colours of a window take a colour first.
                if what.starts_with("DEF") || (last && STYLING.contains(&what)) {
                    s.styling += 1;
                    continue;
                }
                row.verb = st.t(c.at)[7..].to_string();
                (row.target, row.about, row.param) = target(0, "the control made last", &ctrls);
                row.rest = rest_from(1);
                row.text = match what {
                    "DATA" | "TIP" => text(1),
                    _ => None,
                };
            } else if c.func.is_none()
                && matches!(
                    up,
                    "GUICTRLDELETE" | "GUICTRLSENDMSG" | "GUICTRLSENDTODUMMY"
                )
            {
                row.verb = st.t(c.at)[7..].to_string();
                if up == "GUICTRLSENDMSG" {
                    row.verb = format!("SendMsg {}", arg(1));
                }
                (row.target, row.about, row.param) = target(0, "the control made last", &ctrls);
                row.rest = rest_from(1);
            } else if c.func.is_none()
                && matches!(
                    up,
                    "WINSETSTATE"
                        | "WINSETONTOP"
                        | "WINMOVE"
                        | "WINACTIVATE"
                        | "WINCLOSE"
                        | "WINKILL"
                        | "WINSETTITLE"
                        | "WINSETTRANS"
                )
            {
                row.verb = st.t(c.at).to_string();
                (row.target, row.about, row.param) = target(0, "the window", &wins);
                row.rest = rest_from(2);
                if up == "WINSETTITLE" {
                    row.text = text(2);
                }
            } else if c.func.is_none()
                && up.starts_with("CONTROL")
                && matches!(
                    &up[7..],
                    "MOVE"
                        | "FOCUS"
                        | "SETTEXT"
                        | "COMMAND"
                        | "ENABLE"
                        | "DISABLE"
                        | "HIDE"
                        | "SHOW"
                )
            {
                row.verb = st.t(c.at).to_string();
                (row.target, row.about, row.param) = target(2, "the control", &ctrls);
                row.rest = format!("in {} {}", arg(0), rest_from(3));
                if up == "CONTROLSETTEXT" {
                    row.text = text(3);
                }
            } else if c.func.is_none()
                && matches!(
                    up,
                    "TOOLTIP"
                        | "TRAYTIP"
                        | "SPLASHTEXTON"
                        | "SPLASHIMAGEON"
                        | "SPLASHOFF"
                        | "PROGRESSON"
                        | "PROGRESSSET"
                        | "PROGRESSOFF"
                )
            {
                row.verb = st.t(c.at).to_string();
                row.rest = rest_from(0);
                row.text = match up {
                    "TOOLTIP" => text(0),
                    "TRAYTIP" | "SPLASHTEXTON" => text(1),
                    _ => None,
                };
            } else if let Some(g) = c.func {
                let verb = up
                    .strip_prefix("_GUICTRL")
                    .and_then(|r| r.split_once('_'))
                    .map(|(_, v)| v);
                if lib && up == "_GUICTRLMENU_TRACKPOPUPMENU" {
                    // A question: it stands under ASKS.
                    continue;
                } else if lib && let Some(verb) = verb {
                    if LOOKS.iter().any(|l| verb.starts_with(l)) {
                        continue;
                    }
                    if QUIET.contains(&verb) {
                        s.quiet += 1;
                        continue;
                    }
                    if verb.starts_with("CREATE") {
                        let kind = &st.t(c.at)[8..];
                        made(&mut s, format!("{kind} (library)"));
                        continue;
                    }
                    row.verb = st.t(c.at).to_string();
                    (row.target, row.about, row.param) = target(0, "the control", &ctrls);
                    row.rest = rest_from(1);
                    row.text = LIB_TEXTS
                        .iter()
                        .find(|(v, _)| *v == verb)
                        .and_then(|&(_, i)| text(i));
                } else if lib && up.starts_with("_GUICTRLCREATE") {
                    made(&mut s, format!("{} (library)", &st.t(c.at)[14..]));
                    continue;
                } else if lib && LIB_STYLING.contains(&up) {
                    s.styling += 1;
                    continue;
                } else if lib && let Some(&(_, t, x)) = LIB_SCREEN.iter().find(|l| l.0 == up) {
                    row.verb = st.t(c.at).to_string();
                    if t != NONE {
                        (row.target, row.about, row.param) = target(t, "the window", &wins);
                    }
                    // A message sent to a window: which one says what it does.
                    if up.ends_with("MESSAGE") {
                        row.verb = format!("{} {}", st.t(c.at), arg(1));
                    }
                    row.rest = rest_from(if t == NONE { 0 } else { t + 1 });
                    if x != NONE {
                        row.text = text(x);
                    }
                } else if lib && up == "_GDIPLUS_GRAPHICSCREATEFROMHWND" {
                    row.verb = "draws on".to_string();
                    (row.target, row.about, row.param) = target(0, "the window", &wins);
                    surfaces.insert(c.stmt, s.rows.len());
                } else if lib
                    && up.starts_with("_GDIPLUS_GRAPHICS")
                    && ["DRAW", "FILL", "CLEAR"]
                        .iter()
                        .any(|w| up[17..].starts_with(w))
                {
                    // Through which surface: the line that gave the
                    // variable its value.
                    let Some(&(a, b)) = args.first() else {
                        continue;
                    };
                    let on = (a + 1 == b && st.toks[a].k == K::Var)
                        .then(|| ix.find_var(st.t(a)))
                        .flatten()
                        .and_then(|var| {
                            let (reached, ws) = self.w.local_value(sc, var, c.stmt);
                            match reached {
                                Reached::One(k) => surfaces.get(&ws[k].stmt).copied(),
                                _ => None,
                            }
                        });
                    if let Some(r) = on {
                        let row = &mut s.rows[r];
                        row.lines.push(st.line);
                    }
                    continue;
                } else if let Some(mk) = ix.makers.get(&g).filter(|_| level > 0) {
                    // A function of the file that makes a control or a
                    // window and gives it back.
                    if mk.kind == "GUI" {
                        row.verb = format!("makes a window (in {})", self.name(g));
                        row.target = self
                            .taken_by(st, c.at)
                            .map_or("(no variable takes it)".to_string(), |p| {
                                text_of(st, p, skip_index(st, p + 1)).to_string()
                            });
                        row.text = mk.text.and_then(text);
                    } else {
                        made(&mut s, format!("{} via {}", mk.kind, self.name(g)));
                        if let Some(v) = mk.text.and_then(text) {
                            s.made_texts.push((c.stmt, mk.kind.clone(), v));
                        }
                        continue;
                    }
                } else if level > 0 && sc.func != Some(g) {
                    // What the called function does with the window or
                    // control it is handed.
                    let (_, by) = self.uses_at(sc, c, g, level, Block::Screen);
                    for (p, us) in by {
                        let (t, about, param) = target(p, "the control", &ctrls);
                        let what: Vec<String> = us.iter().map(|u| self.use_text(u, g)).collect();
                        s.rows.push(ScreenRow {
                            stmt: c.stmt,
                            verb: format!("{}:", self.name(g)),
                            target: t,
                            about,
                            rest: what.join("; "),
                            via: Some(g),
                            does: us,
                            param,
                            ..ScreenRow::default()
                        });
                    }
                    continue;
                } else {
                    continue;
                }
            } else {
                continue;
            }
            s.rows.push(row);
        }
        for r in &mut s.rows {
            if r.verb == "draws on" {
                r.rest = if r.lines.is_empty() {
                    "a drawing surface is made on it".to_string()
                } else {
                    format!(
                        "{} through the surface made here ({})",
                        count(r.lines.len(), "drawing call"),
                        span(&r.lines)
                    )
                };
            }
        }
        e.screen = s;
    }

    // ------------------------------------------------------------- asks

    /// Does the function show a text its caller hands it, in a window of
    /// its own that waits for the user?
    pub fn dialog(&self, g: u32) -> Option<Rc<Dialog>> {
        if let Some(d) = self.dialogs.borrow().get(&g) {
            return d.clone();
        }
        // While it is looked at it is none: a function that calls itself.
        self.dialogs.borrow_mut().insert(g, None);
        let d = self.find_dialog(g).map(Rc::new);
        self.dialogs.borrow_mut().insert(g, d.clone());
        d
    }

    fn find_dialog(&self, g: u32) -> Option<Dialog> {
        let ix = self.ix;
        let e = self.direct(g);
        let sc = self.w.scope(Some(g));
        let params = &self.fx.params[g as usize];
        // The parameter a text is, when it is nothing but that parameter:
        // a text made of the parameter and words of the function's own is
        // a message of the function, not of its caller.
        let param = |name: &str| -> Option<usize> {
            let h = name.strip_prefix('$')?;
            params.iter().position(|p| p.name.eq_ignore_ascii_case(h))
        };
        // (the parameter, is it one part of it). One part: `$PARTS[$I]`
        // where `$PARTS = StringSplit($P, ..)` is the only line that gives
        // `$PARTS` a value.
        let which = |v: &Value| -> Option<(usize, bool)> {
            let h = hole_var(v.only_hole()?);
            if let Some(p) = param(h) {
                return Some((p, false));
            }
            let (name, _) = h.split_once('[')?;
            let var = ix.find_var(name)?;
            let ws = self.w.local_writes(&sc, var);
            let [w] = &ws[..] else {
                return None;
            };
            let (x, y) = w.expr?;
            let st = &ix.stmts[w.stmt];
            (st.is(x, K::Ident, "STRINGSPLIT") && x + 3 < y && st.toks[x + 2].k == K::Var)
                .then(|| param(st.t(x + 2)))
                .flatten()
                .map(|p| (p, true))
        };
        let mut d = Dialog::default();
        let add = |d: &mut Dialog, (p, part): (usize, bool), what: &str| {
            let what = if part {
                format!("{what}, one for each part of it")
            } else {
                what.to_string()
            };
            match d.texts.iter_mut().find(|t| t.0 == p) {
                // The same text in another kind of control, by the way taken.
                Some(t) if !t.1.split(" / ").any(|w| w == what) && t.1.starts_with("text of") => {
                    let _ = write!(t.1, " / {what}");
                }
                Some(_) => {}
                None => d.texts.push((p, what)),
            }
        };
        // A built-in message with a parameter as its text.
        for r in e.asks.iter().filter(|r| r.via.is_none()) {
            for (what, v) in &r.texts {
                if let Some(p) = which(v) {
                    add(&mut d, p, what);
                    d.how = format!("with {}", r.call);
                }
            }
        }
        // A window of its own that shows a parameter, with a loop that
        // waits for a message or a pause.
        let makes_window = e.screen.rows.iter().any(|r| r.verb == "makes a window");
        let waits = (sc.a..sc.b).any(|si| {
            let st = &ix.stmts[si];
            (0..st.toks.len()).any(|i| {
                self.fx.is_getter_at(ix, st, i)
                    || (st.is(i, K::Ident, "SLEEP") && st.is_op(i + 1, "("))
            })
        });
        if makes_window && waits {
            for (_, kind, v) in &e.screen.made_texts {
                if let Some(p) = which(v) {
                    add(&mut d, p, &format!("text of {}", a_kind(kind)));
                    d.how = "in a window of its own".to_string();
                }
            }
            for r in &e.screen.rows {
                if let Some(p) = r.text.as_ref().and_then(which) {
                    let what = if r.verb.starts_with("makes a window") {
                        "title of the window".to_string()
                    } else {
                        format!("text ({})", r.verb)
                    };
                    add(&mut d, p, &what);
                    d.how = "in a window of its own".to_string();
                }
            }
        }
        // A function that hands its parameter on to such a function, or to
        // a function that makes a control with it as the text.
        for c in self.call_toks(&sc).iter() {
            let Some(h) = c.func else {
                continue;
            };
            if h == g {
                continue;
            }
            let st = &ix.stmts[c.stmt];
            let args = arg_ranges(st, c.at);
            let handed = |i: usize| {
                args.get(i)
                    .and_then(|&(a, b)| which(&self.w.value(&sc, c.stmt, a, b, true)))
            };
            if let Some(inner) = self.dialog(h) {
                for (i, what) in &inner.texts {
                    if let Some(p) = handed(*i).filter(|p| !p.1) {
                        add(&mut d, p, what);
                        if d.how.is_empty() {
                            d.how = format!("through {}", self.name(h));
                        }
                    }
                }
            } else if makes_window
                && waits
                && let Some(m) = ix.makers.get(&h)
                && let Some(i) = m.text
                && let Some(p) = handed(i)
            {
                add(&mut d, p, &format!("text of {}", a_kind(&m.kind)));
                d.how = "in a window of its own".to_string();
            }
        }
        if d.texts.is_empty() {
            return None;
        }
        d.texts.sort();
        // What it gives back: the values written into the variable it
        // returns, each with the condition it stands under.
        let mut gives: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let under = |si: usize| -> String {
            let line = ix.stmts[si].line;
            let cond = match then_at(&ix.stmts[si]) {
                Some(t) => Some((si, text_of(&ix.stmts[si], 0, t + 1).to_string())),
                None => sc
                    .arms
                    .under(si)
                    .map(|(h, _)| (h, ix.stmts[h].text.clone())),
            };
            match cond {
                Some((h, text)) => {
                    let mut notes = String::new();
                    let hs = &ix.stmts[h];
                    for i in 0..hs.toks.len() {
                        if hs.toks[i].k == K::Var {
                            let about = self.about(&sc, h, i);
                            if about.contains("made") {
                                let short = about.split(", made").next().unwrap_or("");
                                let _ = write!(notes, " [{}: {short}]", hs.t(i));
                            }
                        }
                    }
                    format!("{line} under `{}`{notes}", clip(&text, 60))
                }
                None => format!("{line}"),
            }
        };
        let mut returned: Vec<u32> = Vec::new();
        for si in sc.a..sc.b {
            let st = &ix.stmts[si];
            let Some(r) = return_at(st) else {
                continue;
            };
            let n = st.toks.len();
            if r + 2 == n && st.toks[r + 1].k == K::Var {
                if let Some(v) = ix.find_var(st.t(r + 1))
                    && !returned.contains(&v)
                {
                    returned.push(v);
                }
            } else if r + 1 < n {
                let key = if plain(st, r + 1, n) {
                    text_of(st, r + 1, n).to_string()
                } else {
                    format!("`{}`", clip(text_of(st, r, n), 70))
                };
                gives.entry(key).or_default().push(under(si));
            }
        }
        for v in returned {
            for w in self.w.local_writes(&sc, v).iter() {
                let st = &ix.stmts[w.stmt];
                let key = match w.expr {
                    Some((a, b)) if plain(st, a, b) => text_of(st, a, b).to_string(),
                    // Not a fixed value: the line as written.
                    _ => {
                        let from = then_at(st).map_or(0, |t| t + 1);
                        format!("`{}`", clip(text_of(st, from, st.toks.len()), 70))
                    }
                };
                gives.entry(key).or_default().push(under(w.stmt));
            }
        }
        d.gives = gives.into_iter().collect();
        Some(d)
    }

    /// The default value of each parameter of a function, as the tokens
    /// of its `Func` line.
    fn defaults(&self, g: u32) -> (usize, Vec<Option<(usize, usize)>>) {
        let ix = self.ix;
        let si = ix.funcs[g as usize].stmts.0 as usize;
        let st = &ix.stmts[si];
        let out = arg_ranges(st, 1)
            .iter()
            .map(|&(a, b)| {
                let mut depth = 0i32;
                (a..b)
                    .find(|&i| {
                        if st.toks[i].k != K::Op {
                            return false;
                        }
                        match st.t(i) {
                            "(" | "[" => depth += 1,
                            ")" | "]" => depth -= 1,
                            "=" => return depth == 0,
                            _ => {}
                        }
                        false
                    })
                    .map(|eq| (eq + 1, b))
            })
            .collect();
        (si, out)
    }

    /// What a condition of function `g` gives when it is decided by
    /// parameters that a call with `nargs` arguments leaves at their
    /// default values: `$VER <> -1` with `$VER = -1` in the `Func` line.
    fn decide(
        &self,
        sc: &Scope,
        g: u32,
        si: usize,
        a: usize,
        b: usize,
        nargs: usize,
    ) -> Option<bool> {
        let ix = self.ix;
        let st = &ix.stmts[si];
        let (a, b) = strip_brackets(st, a, b);
        if a >= b {
            return None;
        }
        if st.is(a, K::Ident, "NOT") {
            return self.decide(sc, g, si, a + 1, b, nargs).map(|v| !v);
        }
        // `And`, `Or` outside brackets: one kind only.
        let mut depth = 0i32;
        let mut cuts: Vec<(usize, bool)> = Vec::new();
        let mut cmp: Option<usize> = None;
        for i in a..b {
            match st.toks[i].k {
                K::Op => match st.t(i) {
                    "(" | "[" => depth += 1,
                    ")" | "]" => depth -= 1,
                    "=" | "==" | "<>" | "<" | ">" | "<=" | ">=" if depth == 0 => {
                        cmp = if cmp.is_none() {
                            Some(i)
                        } else {
                            Some(usize::MAX)
                        };
                    }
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
            if cuts.iter().any(|c| c.1 != and) {
                return None;
            }
            let mut from = a;
            let mut all_known = true;
            for end in cuts.iter().map(|c| c.0).chain([b]) {
                match self.decide(sc, g, si, from, end, nargs) {
                    // One part false decides an And, one part true an Or.
                    Some(v) if v != and => return Some(v),
                    Some(_) => {}
                    None => all_known = false,
                }
                from = end + 1;
            }
            return all_known.then_some(and);
        }
        // The value a side has: a literal, or a parameter left at its
        // default that no line above changes.
        let side = |x: usize, y: usize| -> Option<Lit> {
            let (x, y) = strip_brackets(st, x, y);
            if let Some(l) = literal(st, x, y) {
                return Some(l);
            }
            if x + 1 != y {
                return None;
            }
            let p = self.param_at(sc, si, x)?;
            if p < nargs {
                return None;
            }
            let (fs, defaults) = self.defaults(g);
            let (dx, dy) = (*defaults.get(p)?)?;
            literal(&ix.stmts[fs], dx, dy)
        };
        match cmp {
            Some(usize::MAX) => None,
            Some(op) => {
                let (l, r) = (side(a, op)?, side(op + 1, b)?);
                compare(&l, st.t(op), &r)
            }
            None => side(a, b).map(|v| v.truth()),
        }
    }

    /// Can a line of the library function `g` not be reached by a call
    /// with `nargs` arguments: a condition around it is false with the
    /// parameters the call leaves at their defaults?
    fn ruled_out(&self, sc: &Scope, g: u32, stmt: usize, nargs: usize) -> bool {
        let ix = self.ix;
        let mut a = sc.arms.of(stmt);
        while a != 0 && a != u32::MAX {
            let arm = *sc.arms.arm(a);
            a = arm.parent;
            if arm.open == usize::MAX {
                continue;
            }
            let head = &ix.stmts[arm.head];
            let open = &ix.stmts[arm.open];
            let n = head.toks.len();
            let then = n > 2 && head.is(n - 1, K::Ident, "THEN");
            if (head.is(0, K::Ident, "IF") || head.is(0, K::Ident, "ELSEIF")) && then {
                if self.decide(sc, g, arm.head, 1, n - 1, nargs) == Some(false) {
                    return true;
                }
            } else if head.is(0, K::Ident, "ELSE") && open.is(0, K::Ident, "IF") {
                let m = open.toks.len();
                if m > 2
                    && open.is(m - 1, K::Ident, "THEN")
                    && self.decide(sc, g, arm.open, 1, m - 1, nargs) == Some(true)
                {
                    return true;
                }
            }
        }
        false
    }

    /// The conditions around a statement, the outermost first, as text.
    fn conditions(&self, sc: &Scope, stmt: usize) -> String {
        let ix = self.ix;
        let mut heads: Vec<(usize, usize)> = Vec::new();
        let mut a = sc.arms.of(stmt);
        while a != 0 && a != u32::MAX {
            let arm = sc.arms.arm(a);
            heads.push((arm.head, arm.open));
            a = arm.parent;
        }
        heads.reverse();
        let parts: Vec<String> = heads
            .iter()
            .map(|&(h, open)| {
                let own = format!("{} `{}`", ix.stmts[h].line, clip(&ix.stmts[h].text, 60));
                // An `Else` says little without its `If`, a `Case` without
                // its `Switch`.
                let bare = ix.stmts[h].is(0, K::Ident, "ELSE")
                    || (open != usize::MAX && ix.stmts[open].is(0, K::Ident, "SWITCH"));
                if bare && open != h && open != usize::MAX {
                    format!(
                        "{own} of {} `{}`",
                        ix.stmts[open].line,
                        clip(&ix.stmts[open].text, 50)
                    )
                } else {
                    own
                }
            })
            .collect();
        parts.join(" > ")
    }

    /// The messages a library function shows by itself when it is called
    /// with `nargs` arguments, its own and those of the library functions
    /// it calls: (the function, the row as it stands there, the conditions
    /// around it).
    fn lib_messages(&self, g: u32, nargs: usize, depth: u32, out: &mut Vec<(u32, AskRow, String)>) {
        let ix = self.ix;
        let e = self.direct(g);
        let sc = self.w.scope(Some(g));
        for r in e.asks.iter().filter(|r| r.via.is_none()) {
            if !self.ruled_out(&sc, g, r.stmt, nargs)
                && !out.iter().any(|x| x.0 == g && x.1.stmt == r.stmt)
            {
                out.push((g, r.clone(), self.conditions(&sc, r.stmt)));
            }
        }
        if depth == 0 {
            return;
        }
        for c in self.call_toks(&sc).iter() {
            if let Some(h) = c.func
                && h != g
                && !ix.is_own(h)
                && !self.ruled_out(&sc, g, c.stmt, nargs)
            {
                let n = arg_ranges(&ix.stmts[c.stmt], c.at).len();
                self.lib_messages(h, n, depth - 1, out);
            }
        }
    }

    fn asks(&self, sc: &Scope, calls: &[CallTok], level: u8, e: &mut Effects) {
        let ix = self.ix;
        for c in calls {
            if c.method {
                continue;
            }
            let st = &ix.stmts[c.stmt];
            let args = arg_ranges(st, c.at);
            let text = |i: usize| {
                args.get(i)
                    .map(|&(a, b)| self.w.value(sc, c.stmt, a, b, true))
            };
            let mut row = AskRow {
                stmt: c.stmt,
                verb: "says",
                call: st.t(c.at).to_string(),
                texts: Vec::new(),
                used: Vec::new(),
                via: None,
            };
            if c.func.is_none()
                && let Some(Prim::Ask(texts)) = prim(&c.up)
            {
                for &(i, what) in texts {
                    if let Some(v) = text(i) {
                        row.texts.push((what.to_string(), v));
                    }
                }
                if c.up == "MSGBOX"
                    && let Some(&(a, b)) = args.first()
                    && let Some(flag) = self.w.number(sc, c.stmt, a, b)
                {
                    row.used.push(msgbox_flag(flag));
                }
            } else if let Some(g) = c.func {
                if !ix.is_own(g) && c.up == "_ARRAYDISPLAY" {
                    row.texts.push((
                        "a window with the array".to_string(),
                        text(0).unwrap_or_default(),
                    ));
                } else if !ix.is_own(g) && c.up == "_GUICTRLMENU_TRACKPOPUPMENU" {
                    row.texts
                        .push(("a popup menu".to_string(), text(0).unwrap_or_default()));
                } else if level > 0
                    && let Some(d) = self.dialog(g)
                {
                    for (i, what) in &d.texts {
                        if let Some(v) = text(*i) {
                            row.texts.push((what.clone(), v));
                        }
                    }
                    row.via = Some(g);
                } else if level > 0 && !ix.is_own(g) {
                    // The messages the library function shows by itself.
                    let mut found = Vec::new();
                    self.lib_messages(g, args.len(), 2, &mut found);
                    for (h, r, conds) in found {
                        let mut used = vec![format!(
                            "in {} at {}, under {}",
                            self.name(h),
                            self.line(r.stmt),
                            if conds.is_empty() {
                                "no condition".to_string()
                            } else {
                                conds
                            }
                        )];
                        used.extend(r.used.iter().cloned());
                        e.asks.push(AskRow {
                            stmt: c.stmt,
                            verb: "may show",
                            call: format!("{} (inside {})", r.call, st.t(c.at)),
                            texts: r.texts.clone(),
                            used,
                            via: Some(h),
                        });
                    }
                    continue;
                } else {
                    continue;
                }
            } else {
                continue;
            }
            let (asks, used) = self.used(sc, c.stmt, c.at);
            row.verb = if asks { "asks" } else { "says" };
            row.used.extend(used);
            if let Some(word) = c.after {
                row.used.push(format!(
                    "only when what stands before `{word}` in line {} is {}",
                    st.line,
                    if word == "And" { "true" } else { "false" }
                ));
            }
            e.asks.push(row);
        }
    }

    /// What happens with what the call at `at` gives back: whether it is
    /// used at all, and the lines each outcome leads to.
    fn used(&self, sc: &Scope, si: usize, at: usize) -> (bool, Vec<String>) {
        let ix = self.ix;
        let st = &ix.stmts[si];
        let n = st.toks.len();
        let end = closing(st, at + 1).unwrap_or(n - 1);
        let then = then_at(st);
        let block_if = (st.is(0, K::Ident, "IF") || st.is(0, K::Ident, "ELSEIF"))
            && st.is(n - 1, K::Ident, "THEN");
        let payload = then.map_or(0, |t| t + 1);
        if at == payload && end + 1 == n {
            return (false, Vec::new());
        }
        let cond_end = if block_if { Some(n - 1) } else { then };
        if let Some(t) = cond_end
            && at < t
        {
            let mut out = Vec::new();
            let mut test = self.compared(sc, si, at, end, t);
            if block_if {
                let (arms, close) = branches(ix, si, sc.b);
                let mine = arms.iter().position(|a| a.0 == si).unwrap_or(0);
                let then_lines = lines_of(ix, arms[mine].1, arms[mine].2);
                let other = match arms.get(mine + 1) {
                    Some(&(h, a, b)) if ix.stmts[h].is(0, K::Ident, "ELSE") => {
                        format!("Else {}", lines_of(ix, a, b))
                    }
                    Some(&(h, _, _)) => format!("the next test, line {}", ix.stmts[h].line),
                    None => format!("on at {}", ix.stmts[close].line),
                };
                let _ = write!(test, ": {then_lines}; otherwise: {other}");
            } else {
                let _ = write!(
                    test,
                    ": the rest of the line, `{}`; otherwise: on at the next line",
                    clip(text_of(st, t + 1, n), 70)
                );
            }
            out.push(test);
            return (true, out);
        }
        if st.is(0, K::Ident, "SWITCH") && at == 1 && end + 1 == n {
            let (arms, _) = branches(ix, si, sc.b);
            let mut out = Vec::new();
            for &(h, a, b) in arms.iter().skip(1).take(8) {
                out.push(format!(
                    "{}: {}",
                    clip(&ix.stmts[h].text, 50),
                    lines_of(ix, a, b)
                ));
            }
            return (true, out);
        }
        if return_at(st).is_some_and(|r| r < at) {
            return (
                true,
                vec!["the answer is handed back to the caller".to_string()],
            );
        }
        if let Some(p) = self.taken_by(st, at) {
            let name = st.t(p).to_string();
            let var = ix.find_var(&name);
            let mut out = vec![format!("the answer is kept in {name}")];
            // The lines below that test the variable, up to the next line
            // that gives it another value.
            let mut shown = 0;
            let mut first: Option<String> = None;
            for sj in si + 1..sc.b {
                let s2 = &ix.stmts[sj];
                let names = (0..s2.toks.len())
                    .any(|i| s2.toks[i].k == K::Var && ix.find_var(s2.t(i)) == var);
                let rewritten = writes_of(s2)
                    .iter()
                    .any(|&(q, _)| ix.find_var(s2.t(q)) == var);
                let head = s2.head();
                let tests = matches!(
                    head.as_str(),
                    "IF" | "ELSEIF" | "SWITCH" | "CASE" | "WHILE" | "UNTIL" | "RETURN"
                );
                if names && first.is_none() && (!tests || rewritten) {
                    first = Some(format!(
                        "  not tested before it is used at {}: {}",
                        s2.line,
                        clip(&s2.text, 80)
                    ));
                }
                if rewritten {
                    break;
                }
                if !names || !tests {
                    continue;
                }
                if shown == 5 {
                    out.push("  ...".to_string());
                    break;
                }
                shown += 1;
                let mut line = format!("  {}: {}", s2.line, clip(&s2.text, 70));
                if head == "IF" && s2.is(s2.toks.len() - 1, K::Ident, "THEN") {
                    let (arms, close) = branches(ix, sj, sc.b);
                    let other = match arms.get(1) {
                        Some(&(h, a, b)) if ix.stmts[h].is(0, K::Ident, "ELSE") => {
                            format!("Else {}", lines_of(ix, a, b))
                        }
                        Some(&(h, _, _)) => format!("the next test, line {}", ix.stmts[h].line),
                        None => format!("on at {}", ix.stmts[close].line),
                    };
                    let _ = write!(
                        line,
                        "  -> {}; otherwise: {other}",
                        lines_of(ix, arms[0].1, arms[0].2)
                    );
                }
                out.push(line);
            }
            if shown == 0 {
                out.extend(first);
            }
            return (true, out);
        }
        (
            true,
            vec![format!("the answer is used in: {}", clip(&st.text, 100))],
        )
    }

    /// The comparison the call in `[at, end]` stands in, inside a condition
    /// that ends at `stop`: "when it = $ANSYES (1)".
    fn compared(&self, sc: &Scope, si: usize, at: usize, end: usize, stop: usize) -> String {
        let st = &self.ix.stmts[si];
        let is_cmp = |i: usize| {
            i < stop
                && st.toks[i].k == K::Op
                && ["=", "==", "<>", "<", ">", "<=", ">="].contains(&st.t(i))
        };
        let mut s = if is_cmp(end + 1) {
            // The other side runs up to the next And, Or or the end.
            let mut depth = 0i32;
            let mut to = stop;
            for i in end + 2..stop {
                match st.toks[i].k {
                    K::Op => match st.t(i) {
                        "(" | "[" => depth += 1,
                        ")" | "]" => depth -= 1,
                        _ => {}
                    },
                    K::Ident
                        if depth == 0
                            && ["AND", "OR"]
                                .iter()
                                .any(|w| st.t(i).eq_ignore_ascii_case(w)) =>
                    {
                        to = i;
                        break;
                    }
                    _ => {}
                }
                if depth < 0 {
                    to = i;
                    break;
                }
            }
            let other = text_of(st, end + 2, to);
            let v = self.w.value(sc, si, end + 2, to, false);
            let known = if v.is_whole() && !v.from.is_empty() {
                format!(" ({})", v.as_path())
            } else {
                String::new()
            };
            format!("when it {} {other}{known}", st.t(end + 1))
        } else if at > 0 && st.is(at - 1, K::Ident, "NOT") {
            "when it is 0 or empty (Not)".to_string()
        } else {
            "when it is not 0".to_string()
        };
        let alone = (at == 1 || (at == 2 && st.is(1, K::Ident, "NOT")))
            && (is_cmp(end + 1) || end + 1 == stop);
        let whole_side = !(1..stop).any(|i| {
            st.toks[i].k == K::Ident
                && ["AND", "OR"]
                    .iter()
                    .any(|w| st.t(i).eq_ignore_ascii_case(w))
        });
        if !(alone && whole_side) {
            let _ = write!(s, " (in: {})", clip(text_of(st, 1, stop), 80));
        }
        s
    }

    // ------------------------------------------------------------ other

    fn other(&self, sc: &Scope, calls: &[CallTok], e: &mut Effects) {
        let ix = self.ix;
        for c in calls {
            if c.method {
                continue;
            }
            if let Some(Prim::Other(what)) = prim(&c.up) {
                let st = &ix.stmts[c.stmt];
                let end = closing(st, c.at + 1).map_or(st.toks.len(), |x| x + 1);
                e.other.push(OtherRow {
                    stmt: c.stmt,
                    what: format!("{what}: {}", clip(text_of(st, c.at, end), 110)),
                });
            }
        }
        for (si, st) in ix.stmts.iter().enumerate().take(sc.b).skip(sc.a) {
            let at = then_at(st).map_or(0, |t| t + 1);
            if st.is(at, K::Ident, "EXIT") {
                e.other.push(OtherRow {
                    stmt: si,
                    what: format!("ends the program: {}", clip(&st.text, 110)),
                });
            }
        }
        e.other.sort_by_key(|r| r.stmt);
    }
}

/// "a Label", "an Input".
fn a_kind(kind: &str) -> String {
    let an = kind
        .chars()
        .next()
        .is_some_and(|c| "AEIOUaeiou".contains(c));
    format!("{} {kind}", if an { "an" } else { "a" })
}

/// A value that stands in the source.
#[derive(Clone, Debug, PartialEq)]
enum Lit {
    Num(f64),
    Text(String),
    Bool(bool),
}

impl Lit {
    /// What an `If` makes of it: 0, "" and False are false.
    fn truth(&self) -> bool {
        match self {
            Lit::Num(n) => *n != 0.0,
            Lit::Text(t) => !t.is_empty(),
            Lit::Bool(b) => *b,
        }
    }
}

/// The literal in the tokens `[a, b)`: a number, a text, True or False.
fn literal(st: &Stmt, a: usize, b: usize) -> Option<Lit> {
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

/// A comparison of two literals of the same kind, as AutoIt makes it:
/// numbers by value, texts without regard to case except with `==`.
fn compare(l: &Lit, op: &str, r: &Lit) -> Option<bool> {
    let ord = match (l, r) {
        (Lit::Num(x), Lit::Num(y)) => x.partial_cmp(y)?,
        (Lit::Text(x), Lit::Text(y)) if op == "==" => x.cmp(y),
        (Lit::Text(x), Lit::Text(y)) => x.to_lowercase().cmp(&y.to_lowercase()),
        (Lit::Bool(x), Lit::Bool(y)) => x.cmp(y),
        _ => return None,
    };
    use std::cmp::Ordering::{Equal, Greater, Less};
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

/// The buttons a flag of `MsgBox` gives, with the number each one gives
/// back (AutoIt help, MsgBox).
fn msgbox_flag(flag: i64) -> String {
    let buttons = match flag & 7 {
        0 => "OK (1)",
        1 => "OK (1), Cancel (2)",
        2 => "Abort (3), Retry (4), Ignore (5)",
        3 => "Yes (6), No (7), Cancel (2)",
        4 => "Yes (6), No (7)",
        5 => "Retry (4), Cancel (2)",
        6 => "Cancel (2), Try Again (10), Continue (11)",
        _ => "not told by the flag",
    };
    let icon = match flag & 0x70 {
        16 => ", stop icon",
        32 => ", question icon",
        48 => ", warning icon",
        64 => ", information icon",
        _ => "",
    };
    let modal = if flag & 4096 != 0 {
        ", system modal"
    } else if flag & 8192 != 0 {
        ", task modal"
    } else {
        ""
    };
    let top = if flag & 262144 != 0 { ", topmost" } else { "" };
    format!("flag {flag}: buttons {buttons}{icon}{modal}{top}")
}

/// Is the value in the tokens `[a, b)` a number, a text or a keyword?
fn plain(st: &Stmt, a: usize, b: usize) -> bool {
    signed_number(st, a, b).is_some()
        || (a + 1 == b
            && (st.toks[a].k == K::Str
                || ["TRUE", "FALSE", "DEFAULT", "NULL"]
                    .iter()
                    .any(|w| st.is(a, K::Ident, w))))
}

/// "12", "12-40" for a list of lines.
fn span(lines: &[u32]) -> String {
    match (lines.iter().min(), lines.iter().max()) {
        (Some(a), Some(b)) if a != b => format!("{a}-{b}"),
        (Some(a), _) => a.to_string(),
        _ => String::new(),
    }
}

/// The branches of the block opened at `open`: (the line each starts with,
/// its statements `[from, to)`), and the statement that closes the block.
fn branches(ix: &Index, open: usize, limit: usize) -> (Vec<(usize, usize, usize)>, usize) {
    let mut out: Vec<(usize, usize, usize)> = vec![(open, open + 1, limit)];
    let mut depth = 0i32;
    // An `ElseIf` is itself a branch of a block opened above it.
    let start = if block_effect(&ix.stmts[open]).1 {
        depth = 1;
        open + 1
    } else {
        open
    };
    for (i, st) in ix.stmts.iter().enumerate().take(limit).skip(start) {
        let (opens, branch, closes) = block_effect(st);
        if closes {
            depth -= 1;
            if depth == 0 {
                if let Some(last) = out.last_mut() {
                    last.2 = i;
                }
                return (out, i);
            }
        } else if branch && depth == 1 && i != open {
            if let Some(last) = out.last_mut() {
                last.2 = i;
            }
            out.push((i, i + 1, limit));
        } else if opens {
            depth += 1;
        }
    }
    (out, limit.saturating_sub(1))
}

/// "63864-63866", "63864", "nothing" for the statements `[a, b)`.
fn lines_of(ix: &Index, a: usize, b: usize) -> String {
    if a >= b {
        return "nothing".to_string();
    }
    let (x, y) = (ix.stmts[a].line, ix.stmts[b - 1].line);
    if x == y {
        x.to_string()
    } else {
        format!("{x}-{y}")
    }
}

// ------------------------------------------------------------- files

struct FileBuild<'m, 'a> {
    m: &'m Model<'a>,
    sc: &'m Scope,
    /// How many calls deep the arguments are followed.
    level: u8,
    rows: Vec<FileRow>,
    texts: Vec<TextRow>,
    /// The row of each `$H = FileOpen(..)`, by statement.
    open_at: HashMap<usize, usize>,
    /// The rows of handles that are not opened here, by what they say.
    loose: HashMap<String, usize>,
    /// The lines that put an XML document in place, with the row of the
    /// file when the tool knows it.
    docs: Vec<(Event, Option<usize>)>,
    /// Calls of functions that open another XML file and open the former
    /// one again before they give back.
    neutral: Vec<Event>,
}

impl FileBuild<'_, '_> {
    fn value(&self, si: usize, range: Option<&(usize, usize)>) -> Option<Value> {
        range.map(|&(a, b)| self.m.w.value(self.sc, si, a, b, false))
    }

    fn push(&mut self, row: FileRow) -> usize {
        self.rows.push(row);
        self.rows.len() - 1
    }

    /// The row for a handle the function does not open itself.
    fn loose(&mut self, stmt: usize, handle: &str, place: String, param: Option<usize>) -> usize {
        if let Some(&r) = self.loose.get(&place) {
            return r;
        }
        let r = self.push(FileRow {
            stmt,
            verb: "read".to_string(),
            place: place.clone(),
            handle: handle.to_string(),
            param,
            ..FileRow::default()
        });
        self.loose.insert(place, r);
        r
    }

    /// First the lines that open a file or an XML document: what a later
    /// line writes into depends on them.
    fn opens(&mut self, calls: &[CallTok]) {
        let (m, sc) = (self.m, self.sc);
        let ix = m.ix;
        for c in calls {
            if c.method {
                continue;
            }
            let st = &ix.stmts[c.stmt];
            let args = arg_ranges(st, c.at);
            let ev = Event {
                stmt: c.stmt,
                inline: c.inline,
            };
            if c.up == "FILEOPEN" && c.func.is_none() {
                let mode = match args.get(1) {
                    None => Some(0),
                    Some(&(a, b)) => m.w.number(sc, c.stmt, a, b),
                };
                let (verb, mut words) = match mode {
                    Some(n) => open_words(n),
                    None => (
                        "open",
                        vec![format!(
                            "mode {}: not a number the text fixes",
                            args.get(1).map_or("", |&(a, b)| text_of(st, a, b))
                        )],
                    ),
                };
                if let (Some(n), Some(&(a, b))) = (mode, args.get(1))
                    && signed_number(st, a, b).is_none()
                {
                    words.insert(0, format!("mode {n}"));
                }
                let handle = m
                    .taken_by(st, c.at)
                    .map_or(String::new(), |p| st.t(p).to_string());
                let taken = !handle.is_empty();
                let r = self.push(FileRow {
                    stmt: c.stmt,
                    verb: verb.to_string(),
                    path: self.value(c.stmt, args.first()),
                    words,
                    handle,
                    ..FileRow::default()
                });
                if taken {
                    self.open_at.insert(c.stmt, r);
                }
            } else if let Some(g) = c.func {
                if !ix.is_own(g) && c.up == "_XMLFILEOPEN" {
                    let r = self.push(FileRow {
                        stmt: c.stmt,
                        verb: "open xml".to_string(),
                        path: self.value(c.stmt, args.first()),
                        ..FileRow::default()
                    });
                    self.docs.push((ev, Some(r)));
                } else if m.leaves_doc[g as usize] {
                    self.docs.push((ev, None));
                } else if m.reach[g as usize] & OPENS_DOC != 0 {
                    self.neutral.push(ev);
                }
            }
        }
    }

    /// The row a handle or a file name in the tokens `[a, b)` belongs to.
    fn file_ref(&mut self, si: usize, a: usize, b: usize, verb: &str) -> usize {
        let (m, sc) = (self.m, self.sc);
        let ix = m.ix;
        let st = &ix.stmts[si];
        if a + 1 == b
            && st.toks[a].k == K::Var
            && let Some(var) = ix.find_var(st.t(a))
        {
            let name = st.t(a);
            if m.w.is_local(sc, var, st.line) {
                let (reached, ws) = m.w.local_value(sc, var, si);
                let opens: Vec<usize> = ws
                    .iter()
                    .filter_map(|w| self.open_at.get(&w.stmt).copied())
                    .collect();
                match reached {
                    Reached::One(k) => {
                        if let Some(&r) = self.open_at.get(&ws[k].stmt) {
                            return r;
                        }
                        // `$S = FileFindFirstFile(..)`: a search, not a file.
                        let ws_st = &ix.stmts[ws[k].stmt];
                        let searched = (0..ws_st.toks.len())
                            .any(|i| ws_st.is(i, K::Ident, "FILEFINDFIRSTFILE"));
                        if searched
                            && let Some(r) = self
                                .rows
                                .iter()
                                .position(|r| r.stmt == ws[k].stmt && r.verb == "list")
                        {
                            return r;
                        }
                        if ws[k].expr.is_none() {
                            let line = ix.stmts[ws[k].stmt].line;
                            return self.loose(
                                si,
                                name,
                                format!("the file in {name} (it gets its value at {line})"),
                                None,
                            );
                        }
                        // A variable that holds a file name: a path.
                    }
                    Reached::Several if !opens.is_empty() => {
                        let lines: Vec<String> = opens
                            .iter()
                            .map(|&r| ix.stmts[self.rows[r].stmt].line.to_string())
                            .collect();
                        return self.loose(
                            si,
                            name,
                            format!(
                                "the file open in {name}: opened at {}, by the way taken",
                                lines.join(" or ")
                            ),
                            None,
                        );
                    }
                    Reached::Several => {}
                    Reached::Nothing => {
                        let param = m.param_at(sc, si, a);
                        let place = match param {
                            Some(p) => {
                                format!("the file in {name} (parameter {} of this function)", p + 1)
                            }
                            None => format!("the file in {name} (no line above gives it a value)"),
                        };
                        return self.loose(si, name, place, param);
                    }
                }
            } else {
                // A global: the function may open it itself, above.
                let opened: Vec<usize> = self
                    .open_at
                    .values()
                    .copied()
                    .filter(|&r| self.rows[r].handle.eq_ignore_ascii_case(name))
                    .collect();
                let place = if opened.is_empty() {
                    format!("the file open in {name} (a global, not opened in this function)")
                } else {
                    let mut lines: Vec<u32> = opened
                        .iter()
                        .map(|&r| ix.stmts[self.rows[r].stmt].line)
                        .collect();
                    lines.sort_unstable();
                    if let [r] = opened[..]
                        && self.rows[r].stmt < si
                    {
                        return r;
                    }
                    let lines: Vec<String> = lines.iter().map(u32::to_string).collect();
                    format!(
                        "the file open in {name} (a global, opened here at {})",
                        lines.join(", ")
                    )
                };
                return self.loose(si, name, place, None);
            }
        }
        let path = m.w.value(sc, si, a, b, false);
        // The line before that did the same to the same file by its name:
        // one row for them, as long as no other line touched the file in
        // between.
        let last = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| r.stmt <= si && r.path.as_ref() == Some(&path))
            .max_by_key(|(i, r)| (r.stmt, *i))
            .map(|(i, _)| i);
        if let Some(r) = last
            && self.rows[r].by_name
            && self.rows[r].verb == verb
        {
            return r;
        }
        self.push(FileRow {
            stmt: si,
            verb: verb.to_string(),
            path: Some(path),
            by_name: true,
            ..FileRow::default()
        })
    }

    /// The row of the XML document a change made at `stmt` is saved into.
    fn doc_at(&mut self, stmt: usize) -> usize {
        let (m, sc) = (self.m, self.sc);
        let ix = m.ix;
        let events: Vec<Event> = self.docs.iter().map(|d| d.0).collect();
        let lib_call = |si: usize| -> Option<u32> {
            // The library function that put the document in place there.
            m.call_toks_of(si)
                .into_iter()
                .find(|&g| !ix.is_own(g) && m.leaves_doc[g as usize])
        };
        match sc.arms.reaching(&events, stmt) {
            Reached::One(k) => {
                let at = self.docs[k].0.stmt;
                let line = ix.stmts[at].line;
                if let Some(r) = self.docs[k].1 {
                    return r;
                }
                // A function that opens the file named last again puts
                // that file in the place of a document that was made and
                // never opened.
                let mut all = events.clone();
                all.extend(self.neutral.iter().copied());
                all.sort_by_key(|e| e.stmt);
                let later = match sc.arms.reaching(&all, stmt) {
                    Reached::One(j) if all[j].stmt != at => Some(all[j].stmt),
                    Reached::Several => Some(usize::MAX),
                    _ => None,
                };
                let place = match (later, lib_call(at)) {
                    (Some(usize::MAX), _) => format!(
                        "the XML document made at {line}, or the file opened before it: \
                         calls in between open that file again"
                    ),
                    (Some(l), _) => format!(
                        "the file that was open before the document of line {line} was made: \
                         the call at {} opens it again",
                        ix.stmts[l].line
                    ),
                    (None, Some(g)) if !m.sets_keeper(g) => format!(
                        "the XML document made at {line}, saved under the name of the file \
                         opened before: {} sets no file name",
                        m.name(g)
                    ),
                    _ => format!("the XML document as the call at {line} left it"),
                };
                self.loose(stmt, "", place, None)
            }
            Reached::Nothing => self.loose(stmt, "", OPEN_AT_CALL.to_string(), None),
            Reached::Several => {
                let lines: Vec<String> = self
                    .docs
                    .iter()
                    .take(6)
                    .map(|d| ix.stmts[d.0.stmt].line.to_string())
                    .collect();
                self.loose(
                    stmt,
                    "",
                    format!(
                        "the XML document open at that moment: opened at {}{}, by the way taken",
                        lines.join(", "),
                        if self.docs.len() > 6 { " .." } else { "" }
                    ),
                    None,
                )
            }
        }
    }

    /// Every other file call, in order.
    fn rest(&mut self, calls: &[CallTok]) {
        let (m, sc) = (self.m, self.sc);
        let ix = m.ix;
        for c in calls {
            let st = &ix.stmts[c.stmt];
            let args = arg_ranges(st, c.at);
            if c.method {
                // `$DOC.save(file)`, `$DOC.load(file)`.
                let verb = match c.up.as_str() {
                    "SAVE" => "write",
                    "LOAD" => "read",
                    _ => continue,
                };
                if let [(a, b)] = args[..] {
                    let mut row = FileRow {
                        stmt: c.stmt,
                        verb: verb.to_string(),
                        path: Some(m.w.value(sc, c.stmt, a, b, false)),
                        ..FileRow::default()
                    };
                    row.words.push(format!("the object's .{}", st.t(c.at)));
                    self.push(row);
                }
                continue;
            }
            let builtin = if c.func.is_none() { prim(&c.up) } else { None };
            match builtin {
                Some(Prim::Open) => {}
                Some(Prim::Close) => {
                    if let Some(&(a, b)) = args.first() {
                        let r = self.file_ref(c.stmt, a, b, "read");
                        self.rows[r].closed.push(st.line);
                    }
                }
                Some(Prim::Through(write, text)) => {
                    let Some(&(a, b)) = args.first() else {
                        continue;
                    };
                    let verb = if write { "append" } else { "read" };
                    let r = self.file_ref(c.stmt, a, b, verb);
                    let row = &mut self.rows[r];
                    if row.stmt == c.stmt && row.path.is_some() && row.handle.is_empty() && write {
                        row.words.push(
                            "a file name, not a handle: the text is added at the end".to_string(),
                        );
                    }
                    if write {
                        row.writes.push(st.line);
                        if row.path.is_none() {
                            row.verb = "write".to_string();
                        }
                        let v = self.value(c.stmt, args.get(text));
                        let shown = v.as_ref().map_or(String::new(), Value::as_path);
                        self.texts.push(TextRow {
                            stmt: c.stmt,
                            file: Some(r),
                            what: "line".to_string(),
                            text: shown,
                        });
                    } else {
                        row.reads.push(st.line);
                    }
                }
                Some(Prim::Path(verb, i)) => {
                    let mut row = FileRow {
                        stmt: c.stmt,
                        verb: verb.to_string(),
                        path: self.value(c.stmt, args.get(i)),
                        ..FileRow::default()
                    };
                    if c.up == "DIRREMOVE" {
                        row.words.push(match args.get(1) {
                            None => "only when it is empty".to_string(),
                            Some(&(a, b)) => match m.w.number(sc, c.stmt, a, b) {
                                Some(0) => "only when it is empty".to_string(),
                                Some(1) => "with all that is in it".to_string(),
                                _ => format!("flag {}", text_of(st, a, b)),
                            },
                        });
                    }
                    self.push(row);
                }
                Some(Prim::Pair(verb, from, to, flag)) => {
                    let mut row = FileRow {
                        stmt: c.stmt,
                        verb: verb.to_string(),
                        path: self.value(c.stmt, args.get(from)),
                        to: self.value(c.stmt, args.get(to)),
                        ..FileRow::default()
                    };
                    if flag != NONE {
                        match args.get(flag) {
                            None => row.words.push("does not overwrite".to_string()),
                            Some(&(a, b)) => match m.w.number(sc, c.stmt, a, b) {
                                Some(n) => {
                                    row.words.push(
                                        if n & 1 != 0 {
                                            "overwrites"
                                        } else {
                                            "does not overwrite"
                                        }
                                        .to_string(),
                                    );
                                    if n & 8 != 0 {
                                        row.words.push("makes the folders".to_string());
                                    }
                                }
                                None => row.words.push(format!("flag {}", text_of(st, a, b))),
                            },
                        }
                    }
                    self.push(row);
                }
                Some(Prim::Run(i)) => {
                    let mut row = FileRow {
                        stmt: c.stmt,
                        verb: "run".to_string(),
                        path: self.value(c.stmt, args.get(i)),
                        ..FileRow::default()
                    };
                    if c.up.starts_with("SHELLEXECUTE")
                        && let Some(v) = self.value(c.stmt, args.get(1))
                        && !v.pieces.is_empty()
                    {
                        row.detail.push(format!("with: {}", v.as_path()));
                    }
                    if c.up.ends_with("WAIT") {
                        row.words.push("waits for it to end".to_string());
                    }
                    self.push(row);
                }
                Some(Prim::Ini(what)) => {
                    let part = |i: usize| {
                        self.value(c.stmt, args.get(i))
                            .map_or(String::new(), |v| v.as_path())
                    };
                    let text = match what {
                        "write" => format!("[{}] {} = {}", part(1), part(2), part(3)),
                        "read" => format!("[{}] {}  (when missing: {})", part(1), part(2), part(3)),
                        "delete" if args.len() > 2 => format!("[{}] {}", part(1), part(2)),
                        _ => format!("[{}]", part(1)),
                    };
                    self.texts.push(TextRow {
                        stmt: c.stmt,
                        file: None,
                        what: format!("ini {what}"),
                        text: format!("{text}  in {}", part(0)),
                    });
                }
                Some(Prim::Reg(what)) => {
                    let part = |i: usize| {
                        self.value(c.stmt, args.get(i))
                            .map_or(String::new(), |v| v.as_path())
                    };
                    let text = match what {
                        "write" => format!("{} \\ {} = {}", part(0), part(1), part(3)),
                        _ => format!("{} \\ {}", part(0), part(1)),
                    };
                    self.texts.push(TextRow {
                        stmt: c.stmt,
                        file: None,
                        what: format!("registry {what}"),
                        text,
                    });
                }
                Some(Prim::Ask(_) | Prim::Other(_)) | None => {}
            }
            let Some(g) = c.func else {
                continue;
            };
            let lib = !ix.is_own(g);
            if lib && c.up == "_XMLFILEOPEN" {
                continue;
            }
            if lib && let Some(&(_, verb, i)) = LIB_FILES.iter().find(|l| l.0 == c.up) {
                self.push(FileRow {
                    stmt: c.stmt,
                    verb: verb.to_string(),
                    path: self.value(c.stmt, args.get(i)),
                    ..FileRow::default()
                });
                continue;
            }
            // A call of itself does again what its own rows say.
            if sc.func == Some(g) {
                continue;
            }
            // What the called function does with a path or a handle it is
            // handed.
            let (vals, by) = m.uses_at(sc, c, g, self.level, Block::Files);
            let names_path = !by.is_empty();
            // A use that names two parameters stands under the first.
            let mut told: Vec<(u32, u32, String)> = Vec::new();
            let mut first_row: Option<usize> = None;
            for (p, mut us) in by {
                let Some(&(a, b)) = args.get(p) else {
                    continue;
                };
                let before = us.len();
                us.retain(|u| !told.contains(&(u.line, u.func, u.verb.clone())));
                // What was told under an argument before names this one too.
                if us.len() < before
                    && let Some(r) = first_row
                    && let Some(v) = vals.get(p).cloned().flatten()
                {
                    self.rows[r].others.push(v);
                }
                if us.is_empty() {
                    continue;
                }
                told.extend(us.iter().map(|u| (u.line, u.func, u.verb.clone())));
                let strongest = VERBS
                    .iter()
                    .find(|v| us.iter().any(|u| u.verb == **v))
                    .map(|v| v.to_string());
                let pname = &m.fx.params[g as usize][p].name;
                let what: Vec<String> = us.iter().map(|u| m.use_text(u, g)).collect();
                // The last thing that changes the file says what becomes
                // of it; when nothing changes it, the strongest reading.
                let verb = us
                    .iter()
                    .rev()
                    .find(|u| !READS.contains(&u.verb.as_str()))
                    .map(|u| u.verb.clone())
                    .or_else(|| {
                        VERBS
                            .iter()
                            .find(|v| us.iter().any(|u| u.verb == **v))
                            .map(|v| v.to_string())
                    })
                    .unwrap_or_else(|| "read".to_string());
                if us.iter().any(|u| u.handle) {
                    let r = self.file_ref(c.stmt, a, b, &verb);
                    let row = &mut self.rows[r];
                    row.handed.push((st.line, g));
                    if verb == "write" && row.path.is_none() {
                        row.verb = "write".to_string();
                    }
                    row.detail.push(format!(
                        "{} handed to {} as ${pname}, which does:",
                        st.line,
                        m.name(g)
                    ));
                    row.detail
                        .extend(what.into_iter().map(|w| format!("  {w}")));
                    row.does.extend(us);
                    continue;
                }
                // When all that is done is done to one path made from the
                // argument, that path is what the row is about.
                let arg = vals.get(p).cloned().flatten();
                let shown = arg.as_ref().map_or(String::new(), |v| {
                    if v.is_whole() {
                        format!("\"{}\"", v.as_path())
                    } else {
                        v.as_path()
                    }
                });
                let mut paths: Vec<&Value> = us.iter().filter_map(|u| u.path.as_ref()).collect();
                paths.dedup();
                let (path, place, first) = match paths[..] {
                    // The argument is the path itself.
                    [] => (
                        arg.clone(),
                        String::new(),
                        format!("{} gets it as ${pname} and does:", m.name(g)),
                    ),
                    [one] if us.iter().all(|u| u.path.is_some()) => (
                        Some(one.clone()),
                        String::new(),
                        format!("{} gets {shown} as ${pname} and does:", m.name(g)),
                    ),
                    // Several files: the argument is a part of their names.
                    _ => (
                        None,
                        format!("through {}, which gets {shown} as ${pname}:", m.name(g)),
                        String::new(),
                    ),
                };
                // Of several files the strongest thing done says most.
                let verb = match (&path, strongest) {
                    (None, Some(v)) => v,
                    _ => verb,
                };
                let mut detail = Vec::new();
                if !first.is_empty() {
                    detail.push(first);
                }
                detail.extend(what.into_iter().map(|w| format!("  {w}")));
                let r = self.push(FileRow {
                    stmt: c.stmt,
                    verb,
                    path,
                    place,
                    arg,
                    detail,
                    via: Some(g),
                    does: us,
                    ..FileRow::default()
                });
                first_row.get_or_insert(r);
            }
            // A library call that changes the open XML document and saves
            // it: into the file that was opened last. A function of the
            // program that changes the document it finds open does the same.
            let changes = if lib {
                m.savers.contains(&g) && !names_path && !m.leaves_doc[g as usize]
            } else {
                m.changes_doc(g) > 0
            };
            if changes {
                let r = self.doc_at(c.stmt);
                let row = &mut self.rows[r];
                row.xml.push((st.line, c.up.clone()));
                if row.path.is_none() {
                    row.verb = "write".to_string();
                }
            }
        }
    }

    /// The texts a function looks for in the lines it reads from a file:
    /// `$LINE = FileReadLine($F)`, then `StringInStr($LINE, "key=")`.
    fn looks_for(&mut self, calls: &[CallTok]) {
        let (m, sc) = (self.m, self.sc);
        let ix = m.ix;
        // The variables that take a line, with the row of the file.
        let mut line_vars: HashMap<u32, usize> = HashMap::new();
        for c in calls {
            if c.up != "FILEREADLINE" || c.func.is_some() || c.method {
                continue;
            }
            let st = &ix.stmts[c.stmt];
            let Some(p) = m.taken_by(st, c.at) else {
                continue;
            };
            let Some(&(a, b)) = arg_ranges(st, c.at).first() else {
                continue;
            };
            if let Some(v) = ix.find_var(st.t(p)) {
                let r = self.file_ref(c.stmt, a, b, "read");
                line_vars.entry(v).or_insert(r);
            }
        }
        if line_vars.is_empty() {
            return;
        }
        let is_line = |st: &Stmt, i: usize| -> Option<usize> {
            (i < st.toks.len() && st.toks[i].k == K::Var)
                .then(|| ix.find_var(st.t(i)))
                .flatten()
                .and_then(|v| line_vars.get(&v).copied())
        };
        let mut seen: HashSet<(usize, String)> = HashSet::new();
        for c in calls {
            if c.method || c.func.is_some() {
                continue;
            }
            let st = &ix.stmts[c.stmt];
            let args = arg_ranges(st, c.at);
            let Some(&(a, b)) = args.first() else {
                continue;
            };
            if a + 1 != b {
                continue;
            }
            let Some(file) = is_line(st, a) else {
                continue;
            };
            let end = closing(st, c.at + 1).unwrap_or(st.toks.len() - 1);
            // Only in a condition: `StringInStr($LINE, "=")` in a value is
            // a place in the line, not a test of it.
            let head = st.head();
            let tested = match head.as_str() {
                "IF" | "ELSEIF" => {
                    let n = st.toks.len();
                    let then = then_at(st).unwrap_or(n - 1);
                    c.at < then
                }
                "WHILE" | "UNTIL" | "CASE" | "SWITCH" | "SELECT" => true,
                _ => false,
            };
            if !tested {
                continue;
            }
            // The text looked for: the second argument, or what the call is
            // compared with.
            let lit =
                |i: usize| (i < st.toks.len() && st.toks[i].k == K::Str).then(|| st.str_val(i));
            let text = match c.up.as_str() {
                "STRINGINSTR" | "STRINGREGEXP" => args
                    .get(1)
                    .filter(|&&(x, y)| x + 1 == y)
                    .and_then(|&(x, _)| lit(x)),
                "STRINGLEFT" | "STRINGRIGHT" | "STRINGMID" | "STRINGSTRIPWS" => {
                    (st.is_op(end + 1, "=") || st.is_op(end + 1, "=="))
                        .then(|| lit(end + 2))
                        .flatten()
                }
                _ => None,
            };
            let Some(text) = text else {
                continue;
            };
            if text.is_empty() || !seen.insert((c.stmt, text.clone())) {
                continue;
            }
            // What the branch under this test sets.
            let mut sets: Vec<String> = Vec::new();
            let block = (st.is(0, K::Ident, "IF") || st.is(0, K::Ident, "ELSEIF"))
                && st.is(st.toks.len() - 1, K::Ident, "THEN");
            let (from, to) = if block {
                let (arms, _) = branches(ix, c.stmt, sc.b);
                let mine = arms.iter().find(|a| a.0 == c.stmt).copied();
                mine.map_or((c.stmt, c.stmt), |a| (a.1, a.2))
            } else {
                (c.stmt, c.stmt + 1)
            };
            for sj in from..to {
                let s2 = &ix.stmts[sj];
                for (p, decl) in writes_of(s2) {
                    if decl == Decl::Local {
                        continue;
                    }
                    if let Some(v) = ix.find_var(s2.t(p))
                        && ix.globals.contains(&v)
                        && !ix.is_local_at(s2.func, v, s2.line)
                    {
                        let name = format!("${} {}", ix.var_names[v as usize], s2.line);
                        if !sets.contains(&name) {
                            sets.push(name);
                        }
                    }
                }
            }
            let tail = if sets.is_empty() {
                String::new()
            } else {
                let more = if sets.len() > 4 { " .." } else { "" };
                sets.truncate(4);
                format!("  -> sets {}{more}", sets.join(", "))
            };
            self.texts.push(TextRow {
                stmt: c.stmt,
                file: Some(file),
                what: "looks for".to_string(),
                text: format!("\"{text}\"{tail}"),
            });
        }
        self.texts.sort_by_key(|t| t.stmt);
    }
}

/// What a mode of `FileOpen` means (AutoIt help, FileOpen).
fn open_words(mode: i64) -> (&'static str, Vec<String>) {
    let mut words = Vec::new();
    let verb = if mode & 2 != 0 {
        words.push("erases what was there");
        "write"
    } else if mode & 1 != 0 {
        words.push("adds at the end");
        "append"
    } else {
        "read"
    };
    for (bit, word) in [
        (8, "makes the folders"),
        (16, "binary"),
        (32, "UTF-16 LE"),
        (64, "UTF-16 BE"),
        (128, "UTF-8 with BOM"),
        (256, "UTF-8 without BOM"),
        (512, "ANSI"),
        (1024, "UTF-16 LE without BOM"),
        (2048, "UTF-16 BE without BOM"),
        (16384, "reads the whole file to tell the encoding"),
    ] {
        if mode & bit != 0 {
            words.push(word);
        }
    }
    if mode & 3 != 0 && mode & (32 | 64 | 128 | 256 | 512 | 1024 | 2048) == 0 {
        words.push("no encoding flag");
    }
    (verb, words.into_iter().map(str::to_string).collect())
}

// ------------------------------------------------------------ printing

/// How one function is shown.
struct Show<'m, 'a> {
    m: &'m Model<'a>,
    max: usize,
    pad: String,
}

impl Show<'_, '_> {
    fn more(&self, out: &mut String, shown: usize, total: usize) {
        if total > shown {
            w!(
                out,
                "{}  ... {} more (--max {total} shows all)",
                self.pad,
                total - shown
            );
        }
    }

    fn files(&self, e: &Effects, out: &mut String) {
        if e.files.is_empty() {
            return;
        }
        let m = self.m;
        let ix = m.ix;
        let pad = &self.pad;
        let mut by: BTreeMap<&str, usize> = BTreeMap::new();
        for r in &e.files {
            *by.entry(r.verb.as_str()).or_default() += 1;
        }
        let mut kinds: Vec<String> = Vec::new();
        for v in VERBS.iter().chain(&["open"]) {
            if let Some(n) = by.get(v) {
                kinds.push(format!("{n} {v}"));
            }
        }
        w!(
            out,
            "{pad}FILES  {}: {}",
            count(e.files.len(), "row"),
            kinds.join(", ")
        );
        let mut order: Vec<usize> = (0..e.files.len()).collect();
        order.sort_by_key(|&i| (e.files[i].stmt, i));
        let mut notes: Vec<(String, u32, &str)> = Vec::new();
        for &i in order.iter().take(self.max) {
            let r = &e.files[i];
            let st = &ix.stmts[r.stmt];
            let mut head = match (&r.path, &r.to) {
                (Some(p), Some(t)) => format!("{}  ->  {}", p.as_path(), t.as_path()),
                (Some(p), None) => p.as_path(),
                _ => r.place.clone(),
            };
            if !r.words.is_empty() {
                let _ = write!(head, "   [{}]", r.words.join(", "));
            }
            w!(out, "{pad}{:>7}  {:<14} {head}", st.line, r.verb);
            let deep = format!("{pad}{:24}", "");
            w!(out, "{deep}{}", clip(&st.text, 130));
            let mut through = Vec::new();
            let h = if r.handle.is_empty() {
                "it"
            } else {
                r.handle.as_str()
            };
            if !r.writes.is_empty() {
                through.push(format!(
                    "{} through {h} ({})",
                    count(r.writes.len(), "write"),
                    span(&r.writes)
                ));
            }
            if !r.reads.is_empty() {
                through.push(format!(
                    "{} through {h} ({})",
                    count(r.reads.len(), "read"),
                    span(&r.reads)
                ));
            }
            if !r.closed.is_empty() {
                let lines: Vec<String> = r.closed.iter().map(u32::to_string).collect();
                through.push(format!("closed {}", lines.join(", ")));
            }
            if !through.is_empty() {
                w!(out, "{deep}{}", through.join("; "));
            }
            if !r.xml.is_empty() {
                let mut names: BTreeMap<&str, usize> = BTreeMap::new();
                for (_, n) in &r.xml {
                    *names.entry(n.as_str()).or_default() += 1;
                }
                let names: Vec<String> = names.iter().map(|(n, c)| format!("{c} {n}")).collect();
                let lines: Vec<u32> = r.xml.iter().map(|x| x.0).collect();
                w!(
                    out,
                    "{deep}{} saved into it ({}): {}",
                    count(r.xml.len(), "change"),
                    span(&lines),
                    names.join(", ")
                );
            }
            for d in &r.detail {
                let lead = d.len() - d.trim_start().len();
                w!(out, "{deep}{}{}", " ".repeat(lead), clip(d, 400));
            }
            for v in [&r.path, &r.to].into_iter().flatten() {
                for n in &v.from {
                    if !notes.iter().any(|x| x.0 == n.0 && x.1 == n.1) {
                        notes.push((n.0.clone(), n.1, n.2));
                    }
                }
            }
        }
        self.more(out, self.max.min(order.len()), order.len());
        if !notes.is_empty() {
            let list: Vec<String> = notes
                .iter()
                .take(12)
                .map(|(name, line, how)| format!("{name} from line {line} ({how})"))
                .collect();
            w!(
                out,
                "{pad}  read with: {}{}",
                list.join("; "),
                if notes.len() > 12 { "; .." } else { "" }
            );
        }
    }

    fn texts(&self, e: &Effects, out: &mut String) {
        if e.texts.is_empty() {
            return;
        }
        let ix = self.m.ix;
        let pad = &self.pad;
        w!(out, "{pad}INI/TXT  {}", count(e.texts.len(), "row"));
        let mut last: Option<Option<usize>> = None;
        for t in e.texts.iter().take(self.max) {
            if last != Some(t.file) {
                last = Some(t.file);
                if let Some(r) = t.file.map(|f| &e.files[f]) {
                    let name = r.path.as_ref().map_or(r.place.clone(), Value::as_path);
                    let how = if r.handle.is_empty() {
                        String::new()
                    } else if r.path.is_some() {
                        format!("  (through {}, opened {})", r.handle, ix.stmts[r.stmt].line)
                    } else {
                        String::new()
                    };
                    w!(out, "{pad}  in {name}{how}");
                }
            }
            let line = ix.stmts[t.stmt].line;
            match t.what.as_str() {
                "line" => {
                    w!(out, "{pad}{line:>7}  {}", clip(&t.text, 150));
                }
                what => {
                    w!(out, "{pad}{line:>7}  {what}  {}", clip(&t.text, 150));
                }
            }
        }
        self.more(out, self.max.min(e.texts.len()), e.texts.len());
    }

    fn globals(&self, e: &Effects, out: &mut String) {
        let ix = self.m.ix;
        let pad = &self.pad;
        let names = |vars: &[u32]| -> String {
            let mut s: Vec<String> = vars
                .iter()
                .take(8)
                .map(|&v| format!("${}", ix.var_names[v as usize]))
                .collect();
            if vars.len() > 8 {
                s.push(format!("+{} more", vars.len() - 8));
            }
            s.join(" ")
        };
        if e.globals.is_empty() && e.holders.is_empty() {
            return;
        }
        let mut distinct: Vec<u32> = e.globals.iter().map(|g| g.var).collect();
        distinct.sort_unstable();
        distinct.dedup();
        if e.globals.is_empty() {
            w!(
                out,
                "{pad}GLOBALS  no row; {} a window or control made here and {} read by another \
                 function (see SCREEN): {}",
                if e.holders.len() == 1 {
                    "1 global takes".to_string()
                } else {
                    format!("{} globals take", e.holders.len())
                },
                if e.holders.len() == 1 { "is" } else { "are" },
                names(&e.holders)
            );
            return;
        }
        w!(
            out,
            "{pad}GLOBALS  {}: {} changed here and read by another function",
            count(e.globals.len(), "row"),
            count(distinct.len(), "global")
        );
        let mut told: HashSet<u32> = HashSet::new();
        for g in e.globals.iter().take(self.max) {
            let line = ix.stmts[g.stmt].line;
            let note = if told.insert(g.var) {
                let (places, lines) = self.m.readers(g.var, Some(e.func));
                format!(
                    "   [read in {} other {}, {}]",
                    places,
                    if places == 1 { "place" } else { "places" },
                    count(lines, "line")
                )
            } else {
                String::new()
            };
            w!(out, "{pad}{line:>7}  {}{note}", clip(&g.how, 110));
        }
        self.more(out, self.max.min(e.globals.len()), e.globals.len());
        if !e.holders.is_empty() {
            w!(
                out,
                "{pad}  and {} a window or control made here (see SCREEN): {}",
                if e.holders.len() == 1 {
                    "1 global that takes".to_string()
                } else {
                    format!("{} globals that take", e.holders.len())
                },
                names(&e.holders)
            );
        }
    }

    fn screen(&self, e: &Effects, out: &mut String) {
        let s = &e.screen;
        let made: usize = s.made.values().sum();
        if s.rows.is_empty() && made == 0 {
            return;
        }
        let ix = self.m.ix;
        let pad = &self.pad;
        w!(
            out,
            "{pad}SCREEN  {}{}",
            count(s.rows.len(), "row"),
            if made > 0 {
                format!(", and {}", count(made, "control"))
            } else {
                String::new()
            }
        );
        for r in s.rows.iter().take(self.max) {
            let line = ix.stmts[r.stmt].line;
            let mut text = format!("{pad}{line:>7}  {:<16}", r.verb);
            if !r.target.is_empty() {
                let _ = write!(text, " {}", clip(&r.target, 60));
            }
            if let Some(v) = &r.text {
                let _ = write!(text, "  {}", clip(&v.as_text(), 90));
            } else if !r.rest.is_empty() {
                let _ = write!(text, "  {}", clip(&r.rest, 90));
            }
            if !r.about.is_empty() {
                let _ = write!(text, "   [{}]", r.about);
            }
            w!(out, "{text}");
        }
        self.more(out, self.max.min(s.rows.len()), s.rows.len());
        if made > 0 {
            let kinds: Vec<String> = s.made.iter().map(|(k, n)| format!("{k} {n}")).collect();
            let (a, b) = s.made_lines.unwrap_or((0, 0));
            w!(
                out,
                "{pad}  makes {} ({}{}): {}",
                count(made, "control"),
                a,
                if a == b {
                    String::new()
                } else {
                    format!("-{b}")
                },
                kinds.join(", ")
            );
        }
        if s.styling + s.quiet > 0 {
            w!(
                out,
                "{pad}  not listed: {} that only style what was made (font, colour, size) or \
                 hold back drawing",
                count(s.styling + s.quiet, "call")
            );
        }
    }

    fn asks(&self, e: &Effects, out: &mut String) {
        if e.asks.is_empty() {
            return;
        }
        let m = self.m;
        let ix = m.ix;
        let pad = &self.pad;
        w!(out, "{pad}ASKS  {}", count(e.asks.len(), "row"));
        let deep = format!("{pad}{:16}", "");
        let mut shown: Vec<u32> = Vec::new();
        for r in e.asks.iter().take(self.max) {
            let st = &ix.stmts[r.stmt];
            let texts: Vec<String> = r
                .texts
                .iter()
                .filter(|(_, v)| !v.pieces.is_empty() && v.as_text() != "\"\"")
                .map(|(what, v)| format!("{what}: {}", v.as_text()))
                .collect();
            w!(
                out,
                "{pad}{:>7}  {:<5} {}  {}",
                st.line,
                r.verb,
                r.call,
                clip(&texts.join("; "), 170)
            );
            for u in &r.used {
                w!(out, "{deep}{u}");
            }
            if let Some(g) = r.via
                && r.verb == "asks"
                && !shown.contains(&g)
            {
                shown.push(g);
            }
        }
        self.more(out, self.max.min(e.asks.len()), e.asks.len());
        for g in shown {
            let Some(d) = m.dialog(g) else {
                continue;
            };
            if d.gives.is_empty() {
                continue;
            }
            let f = &ix.funcs[g as usize];
            w!(out, "{pad}  {} ({}-{}) gives back:", f.name, f.start, f.end);
            for (value, wheres) in d.gives.iter().take(8) {
                let list: Vec<&str> = wheres.iter().take(6).map(String::as_str).collect();
                w!(
                    out,
                    "{pad}    {value:<4} at {}{}",
                    list.join("; "),
                    if wheres.len() > 6 { "; .." } else { "" }
                );
            }
        }
    }

    fn other(&self, e: &Effects, out: &mut String) {
        if e.other.is_empty() {
            return;
        }
        let pad = &self.pad;
        w!(out, "{pad}OTHER  {}", count(e.other.len(), "row"));
        for r in e.other.iter().take(self.max) {
            w!(out, "{pad}{:>7}  {}", self.m.line(r.stmt), r.what);
        }
        self.more(out, self.max.min(e.other.len()), e.other.len());
    }

    fn blocks(&self, e: &Effects, out: &mut String) {
        self.files(e, out);
        self.texts(e, out);
        self.globals(e, out);
        self.screen(e, out);
        self.asks(e, out);
        self.other(e, out);
    }
}

/// "FILES 3, INI/TXT 0, ..." for the counts of the six blocks.
fn totals(n: &[usize; 6]) -> String {
    let parts: Vec<String> = BLOCKS
        .iter()
        .zip(n)
        .map(|((_, name), n)| format!("{name} {n}"))
        .collect();
    parts.join(", ")
}

/// How a call is reached, in words: "always", "under 120 `If ..`".
fn reached_words(m: &Model, c: &CallRow) -> String {
    let ix = m.ix;
    let mut s = match (c.inline, c.under) {
        (true, _) => "after Then, in the same line".to_string(),
        (false, Some((h, false))) => {
            format!(
                "under {} `{}`",
                ix.stmts[h].line,
                clip(&ix.stmts[h].text, 60)
            )
        }
        (false, Some((h, true))) => format!(
            "in the loop of {} `{}`, which may run no time",
            ix.stmts[h].line,
            clip(&ix.stmts[h].text, 50)
        ),
        (false, None) => "always".to_string(),
    };
    if let Some(word) = c.after {
        let _ = write!(
            s,
            "; behind `{word}`: only when what stands before it is {}",
            if word == "And" { "true" } else { "false" }
        );
    }
    if let Some(l) = c.leaves {
        let _ = write!(s, "; line {} may leave first", ix.stmts[l].line);
    }
    s
}

impl Model<'_> {
    /// The functions of the program reachable from `f`, each once, in the
    /// order a walk through the calls meets them; `f` itself is not among
    /// them.
    pub fn below(&self, f: u32) -> Vec<u32> {
        let mut seen: Vec<bool> = vec![false; self.ix.funcs.len()];
        seen[f as usize] = true;
        let mut out = Vec::new();
        let mut stack: Vec<u32> = self.callees[f as usize].iter().rev().copied().collect();
        while let Some(g) = stack.pop() {
            if seen[g as usize] {
                continue;
            }
            seen[g as usize] = true;
            out.push(g);
            stack.extend(self.callees[g as usize].iter().rev().copied());
        }
        out
    }
}

/// The calls of a function by the function called: the first call of each
/// in line order, with all its calls.
fn by_callee(e: &Effects) -> Vec<(u32, Vec<&CallRow>)> {
    let mut first: Vec<(u32, Vec<&CallRow>)> = Vec::new();
    for c in &e.calls {
        match first.iter_mut().find(|x| x.0 == c.callee) {
            Some(x) => x.1.push(c),
            None => first.push((c.callee, vec![c])),
        }
    }
    first
}

struct Deep<'m, 'a> {
    m: &'m Model<'a>,
    max: usize,
    /// How many calls deep the walk goes; None: to the end.
    depth: Option<usize>,
    seen: Vec<u32>,
    sum: [usize; 6],
    /// Functions that were not walked into because of `depth`.
    cut: usize,
}

impl Deep<'_, '_> {
    fn walk(&mut self, f: u32, depth: usize, out: &mut String) {
        let m = self.m;
        let ix = m.ix;
        let e = m.effects(f);
        let n = e.counts(m, true);
        for (s, n) in self.sum.iter_mut().zip(n) {
            *s += n;
        }
        let show = Show {
            m,
            max: self.max,
            pad: "  ".repeat(depth * 2 + 1),
        };
        show.blocks(&e, out);
        if e.counts(m, false).iter().sum::<usize>() == 0 {
            w!(out, "{}no effect of its own", show.pad);
        }
        // Each function it calls, at the first call; the later calls in
        // the same line.
        for (g, sites) in by_callee(&e) {
            let gf = &ix.funcs[g as usize];
            let c = sites[0];
            let pad = "  ".repeat(depth * 2 + 2);
            let again = if sites.len() > 1 {
                let lines: Vec<String> = sites[1..]
                    .iter()
                    .take(6)
                    .map(|c| m.line(c.stmt).to_string())
                    .collect();
                format!(
                    "; again at {}{}",
                    lines.join(", "),
                    if sites.len() > 7 { " .." } else { "" }
                )
            } else {
                String::new()
            };
            let head = format!(
                "{pad}{:>5}  calls {} ({}-{})  [{}{again}]",
                m.line(c.stmt),
                gf.name,
                gf.start,
                gf.end,
                reached_words(m, c)
            );
            if self.seen.contains(&g) {
                w!(out, "{head}  - shown above");
                continue;
            }
            if self.depth.is_some_and(|d| depth >= d) {
                let below = m.below(g).len();
                w!(
                    out,
                    "{head}  - not walked into (--depth); {} below it",
                    count(below, "function")
                );
                self.cut += 1;
                continue;
            }
            self.seen.push(g);
            w!(out, "{head}");
            self.walk(g, depth + 1, out);
        }
    }
}

/// The functions that show a text of their caller in a window and wait:
/// what `effects` reads as a message or a question.
fn dialogs(m: &Model, out: &mut String) {
    let ix = m.ix;
    let mut n = 0;
    for f in 0..ix.funcs.len() as u32 {
        let Some(d) = m.dialog(f) else {
            continue;
        };
        n += 1;
        let func = &ix.funcs[f as usize];
        let params = &m.fx.params[f as usize];
        let texts: Vec<String> = d
            .texts
            .iter()
            .map(|(p, what)| format!("${} ({what})", params[*p].name))
            .collect();
        let calls = ix.calls.iter().filter(|c| c.callee == f).count();
        w!(
            out,
            "{} ({}-{}){}  shows {}  {}; {}",
            func.name,
            func.start,
            func.end,
            if ix.is_own(f) { "" } else { "  [library]" },
            texts.join(", "),
            d.how,
            count(calls, "call")
        );
        for (value, wheres) in d.gives.iter().take(8) {
            let list: Vec<&str> = wheres.iter().take(6).map(String::as_str).collect();
            w!(
                out,
                "    gives {value:<5} at {}{}",
                list.join("; "),
                if wheres.len() > 6 { "; .." } else { "" }
            );
        }
    }
    w!(
        out,
        "{} a text of the caller and {} for the user.",
        if n == 1 {
            "1 function shows".to_string()
        } else {
            format!("{n} functions show")
        },
        if n == 1 { "waits" } else { "wait" }
    );
    let pass: Vec<&str> = {
        let mut v: Vec<&str> = m.w.pass.iter().map(|&f| m.name(f)).collect();
        v.sort_unstable();
        v
    };
    w!(
        out,
        "A text is read through these (they give back their one parameter, or what a table \
         holds under it): {}",
        if pass.is_empty() {
            "none".to_string()
        } else {
            pass.join(", ")
        }
    );
}

/// The options of `effects`.
#[derive(Default)]
pub struct Opts {
    pub deep: bool,
    pub depth: Option<usize>,
    pub dialogs: bool,
}

pub fn effects(cx: &Ctx, name: &str, opts: &Opts, out: &mut String) {
    let ix = &cx.ix;
    let m = Model::new(ix, cx.facts());
    if opts.dialogs {
        dialogs(&m, out);
        return;
    }
    let word = name.trim();
    let found = if !word.is_empty() && word.bytes().all(|c| c.is_ascii_digit()) {
        word.parse().ok().and_then(|l| ix.func_at(l))
    } else {
        ix.find_func(word)
    };
    let Some(f) = found else {
        w!(out, "no function `{word}` in the original.");
        let key = word.to_ascii_uppercase();
        let near: Vec<&str> = ix
            .funcs
            .iter()
            .filter(|f| !key.is_empty() && f.name.contains(&key))
            .map(|f| f.name.as_str())
            .take(15)
            .collect();
        if !near.is_empty() {
            w!(out, "names holding it: {}", near.join(", "));
        }
        return;
    };
    let func = &ix.funcs[f as usize];
    let e = m.effects(f);
    let below = m.below(f);
    if opts.deep || opts.depth.is_some() {
        w!(
            out,
            "EFFECTS of {} ({}-{}) and of the {} it calls, directly or further down{}",
            func.name,
            func.start,
            func.end,
            count(below.len(), "function"),
            match opts.depth {
                Some(d) => format!(", {d} calls deep"),
                None => String::new(),
            }
        );
        let mut deep = Deep {
            m: &m,
            max: cx.max.unwrap_or(40),
            depth: opts.depth,
            seen: vec![f],
            sum: [0; 6],
            cut: 0,
        };
        deep.walk(f, 0, out);
        if deep.sum.iter().sum::<usize>() == 0 && deep.cut == 0 {
            w!(
                out,
                "none: neither {} nor a function it calls touches a file, changes a global \
                 that another function reads, changes the screen, tells or asks the user \
                 anything, or reaches out of the program.",
                func.name
            );
        } else {
            w!(
                out,
                "totals of the {} shown: {}",
                count(deep.seen.len(), "function"),
                totals(&deep.sum)
            );
            if deep.cut > 0 {
                w!(
                    out,
                    "  {} not walked into: give a larger --depth, or --deep for all",
                    count(deep.cut, "call")
                );
            }
        }
        return;
    }
    w!(
        out,
        "EFFECTS of {} ({}-{})",
        func.name,
        func.start,
        func.end
    );
    let show = Show {
        m: &m,
        max: cx.max.unwrap_or(150),
        pad: String::new(),
    };
    show.blocks(&e, out);
    // The functions it calls, with what each does itself.
    let mut first = by_callee(&e);
    let itself: Vec<String> = first
        .iter()
        .filter(|x| x.0 == f)
        .flat_map(|x| x.1.iter().map(|c| m.line(c.stmt).to_string()))
        .collect();
    first.retain(|x| x.0 != f);
    if !first.is_empty() {
        w!(
            out,
            "CALLS  {} of the program, {} more below them; what each does itself:",
            count(first.len(), "function"),
            below.len() - first.len().min(below.len())
        );
        for (g, sites) in first.iter().take(show.max) {
            let own = m.effects(*g).counts(&m, false);
            let names: Vec<String> = BLOCKS
                .iter()
                .zip(own)
                .filter(|(_, n)| *n > 0)
                .map(|((_, name), n)| format!("{name} {n}"))
                .collect();
            let under = m.below(*g).len();
            w!(
                out,
                "{:>7}  {:<28} {}; {}   [{}{}]",
                m.line(sites[0].stmt),
                m.name(*g),
                if names.is_empty() {
                    "nothing".to_string()
                } else {
                    names.join(", ")
                },
                if under == 0 {
                    "calls nothing".to_string()
                } else {
                    format!("{} below it", count(under, "function"))
                },
                reached_words(&m, sites[0]),
                if sites.len() > 1 {
                    format!("; {} calls", sites.len())
                } else {
                    String::new()
                }
            );
        }
        show.more(out, show.max.min(first.len()), first.len());
    }
    let n = e.counts(&m, false);
    let unread = |out: &mut String, lead: &str| {
        if e.unread.is_empty() {
            return;
        }
        let names: Vec<String> = e
            .unread
            .iter()
            .take(8)
            .map(|&v| format!("${}", ix.var_names[v as usize]))
            .collect();
        w!(
            out,
            "  {lead} {} that no other function reads: {}{}",
            count(e.unread.len(), "global"),
            names.join(" "),
            if e.unread.len() > 8 { " .." } else { "" }
        );
    };
    if n.iter().sum::<usize>() == 0 {
        w!(
            out,
            "none: {} itself touches no file, changes no global that another function reads, \
             changes nothing on the screen, tells and asks the user nothing, and does not \
             reach out of the program.",
            func.name
        );
        unread(out, "it changes");
    } else {
        w!(out, "totals: {}", totals(&n));
        unread(out, "left out: it changes");
    }
    if !itself.is_empty() {
        w!(out, "  it calls itself at {}", itself.join(", "));
    }
    if first.is_empty() {
        w!(
            out,
            "It calls no {}function of the program.",
            if itself.is_empty() { "" } else { "other " }
        );
        return;
    }
    // What the functions below it do, all of them.
    let mut sum = [0usize; 6];
    let mut doing = 0;
    for &g in &below {
        let c = m.effects(g).counts(&m, true);
        if c.iter().sum::<usize>() > 0 {
            doing += 1;
        }
        for (s, c) in sum.iter_mut().zip(c) {
            *s += c;
        }
    }
    if doing == 0 {
        w!(
            out,
            "Below it: the {} it calls, directly or further down, {} none of this either.",
            count(below.len(), "function"),
            if below.len() == 1 { "does" } else { "do" }
        );
    } else {
        w!(
            out,
            "Below it: {} of the {} it calls, directly or further down, do something of this: {}.",
            doing,
            count(below.len(), "function"),
            totals(&sum)
        );
        w!(
            out,
            "  `effects {} --deep` shows them all, `--depth 1` only the ones it calls itself.",
            func.name
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{ctx, real};

    /// A small program: four library functions in front (their names begin
    /// with `_`), then the program's own.
    const SAMPLE: &str = r#"Func _XMLFILEOPEN($STRXMLFILE, $STRNSURL = "", $IVER = -1)
If $IVER <> -1 Then
If $IVER > 0 Then
MsgBox(16, "Error:", "Bad version " & $IVER)
EndIf
Else
$STRFILE = $STRXMLFILE
$OBJDOC.Load($STRFILE)
EndIf
Return 1
EndFunc
Func _XMLSAVEDOC($SFILE = "")
If $SFILE = "" Then $SFILE = $STRFILE
$OBJDOC.save($SFILE)
EndFunc
Func _XMLCREATECHILDNODE($PATH, $NODE, $VALUE = "")
$OBJDOC.selectNodes($PATH)
_XMLSAVEDOC($STRFILE)
EndFunc
Func _XMLCREATEFILE($STRPATH, $STRROOT, $FOVERWRITE = False, $VER = -1)
Local $FE = FileExists($STRPATH)
If $FE And Not $FOVERWRITE Then
Local $RETVAL = MsgBox(4097, "File Exists:", "Click OK to overwrite file or cancel to exit.")
If $RETVAL = 1 Then
FileCopy($STRPATH, $STRPATH & ".bak", 1)
FileDelete($STRPATH)
Else
Return -1
EndIf
EndIf
If $VER <> -1 Then
MsgBox(0, "Error:", "No version " & $VER)
EndIf
$OBJDOC.save($STRPATH)
Return 1
EndFunc
Global $APPDIR = @ScriptDir & "\data\"
Global $OBJDOC, $STRFILE
Global $ODICT = 0
Global $LIST = ""
Global $SEEN = 0
Global $LONELY = 0
Global $WIN, $BTN, $NEVER
Func T($TEXT)
If $ODICT = 0 Then Return $TEXT
If $ODICT.Exists($TEXT) Then Return $ODICT.Item($TEXT)
Return $TEXT
EndFunc
Func PUT($H, $TEXT)
FileWriteLine($H, $TEXT)
EndFunc
Func WIPE($NAME, $EXT = ".bak")
If $EXT = Default Then $EXT = ".old"
FileDelete($APPDIR & $NAME & $EXT)
EndFunc
Func ADD(ByRef $A, $ITEM)
$A &= $ITEM
EndFunc
Func SAVE($ID)
Local $F = FileOpen($APPDIR & $ID & ".txt", 2)
FileWriteLine($F, "first=" & $ID)
PUT($F, "second")
FileClose($F)
WIPE($ID)
WIPE($ID, Default)
IniWrite($APPDIR & "set.ini", "main", "last", $ID)
ADD($LIST, $ID)
$SEEN = 1
$LONELY = 2
EndFunc
Func READER()
Return $SEEN & $LIST
EndFunc
Func ASK($TEXT, $TITLE = "")
Local $D = GUICreate($TITLE, 300, 100)
GUICtrlCreateLabel($TEXT, 10, 10)
Local $YES = GUICtrlCreateButton("Yes", 10, 50)
Local $NO = GUICtrlCreateButton("No", 100, 50)
GUISetState(@SW_SHOW)
Local $RET = 0
While 1
Switch GUIGetMsg()
Case $YES
$RET = 1
ExitLoop
Case $NO
$RET = 2
ExitLoop
EndSwitch
WEnd
GUIDelete($D)
Return $RET
EndFunc
Func BUILD()
$WIN = GUICreate("Tool", 400, 300)
$BTN = GUICtrlCreateButton(T("Go"), 10, 10)
GUICtrlSetTip(-1, "Starts it")
GUICtrlSetFont(-1, 12)
GUISetState(@SW_SHOW, $WIN)
EndFunc
Func ACT()
If ASK(T("Delete it?")) = 1 Then
FileDelete($APPDIR & "x.txt")
Else
GUICtrlSetData($BTN, "kept")
EndIf
If $SEEN Or ASK("Again?") Then Exit
MsgBox(4 + 32, "Sure?", "Really?")
GUICtrlSetData($NEVER, "lost")
EndFunc
Func MAKE($FILE)
_XMLCREATEFILE($FILE, "Root")
_XMLCREATECHILDNODE("//Root", "A")
_XMLFILEOPEN($FILE)
_XMLCREATECHILDNODE("//Root", "B")
EndFunc
Func NOTHING($A)
Return $A + 1
EndFunc
Func OUTER()
If $SEEN Then SAVE("a")
NOTHING(1)
EndFunc
"#;

    fn run(cx: &Ctx, name: &str, opts: &Opts) -> String {
        let mut out = String::new();
        effects(cx, name, opts, &mut out);
        out
    }

    fn one(cx: &Ctx, name: &str) -> String {
        run(cx, name, &Opts::default())
    }

    /// Every line of `want` stands in `out`, in this order, each as a whole
    /// line without regard to the blanks in front.
    #[track_caller]
    fn lines_in(out: &str, want: &[&str]) {
        let mut rest = out.lines();
        for w in want {
            assert!(
                rest.any(|l| l.trim_start() == *w),
                "missing, or not in this order: `{w}` in\n{out}"
            );
        }
    }

    #[test]
    fn a_file_written_through_a_handle_that_is_handed_on() {
        let cx = ctx(SAMPLE);
        let out = one(&cx, "SAVE");
        lines_in(
            &out,
            &[
                "EFFECTS of SAVE (59-70)",
                "FILES  3 rows: 2 delete, 1 write",
                // Mode 2 of FileOpen: the file is emptied first.
                r"60  write          <app>\data\<$ID>.txt   [erases what was there, no encoding flag]",
                "1 write through $F (61); closed 63",
                "62 handed to PUT as $H, which does:",
                "write 50",
                "INI/TXT  2 rows",
                r"in <app>\data\<$ID>.txt  (through $F, opened 60)",
                "61  first=<$ID>",
                r"66  ini write  [main] last = <$ID>  in <app>\data\set.ini",
                "totals: FILES 3, INI/TXT 2, GLOBALS 2, SCREEN 0, ASKS 0, OTHER 0",
            ],
        );
        // PUT itself: the file is its parameter.
        lines_in(
            &one(&cx, "PUT"),
            &[
                "50  write          the file in $H (parameter 1 of this function)",
                "1 write through $H (50)",
                "50  <$TEXT>",
            ],
        );
    }

    #[test]
    fn a_path_a_called_function_makes_from_its_argument() {
        let cx = ctx(SAMPLE);
        // WIPE($ID): $EXT is left at the default of the Func line.
        // WIPE($ID, Default): line 53 puts ".old" in the place of Default.
        lines_in(
            &one(&cx, "SAVE"),
            &[
                r"64  delete         <app>\data\<$ID>.bak",
                "WIPE gets <$ID> as $NAME and does:",
                r"delete 54 of <app>\data\<$ID>.bak",
                r"65  delete         <app>\data\<$ID>.old",
                r"delete 54 of <app>\data\<$ID>.old",
            ],
        );
        // In WIPE itself the extension is open, and line 53 is no change
        // of what the caller handed in.
        lines_in(
            &one(&cx, "WIPE"),
            &[r"54  delete         <app>\data\<$NAME><$EXT>"],
        );
        // Two calls deep: OUTER hands "a" to SAVE, SAVE hands it to WIPE.
        lines_in(
            &one(&cx, "OUTER"),
            &[
                "121  delete         through SAVE, which gets \"a\" as $ID:",
                r"write 60 of <app>\data\a.txt [erases what was there, no encoding flag]",
                r"delete 54 in WIPE of <app>\data\a.bak",
                r"delete 54 in WIPE of <app>\data\a.old",
            ],
        );
    }

    #[test]
    fn a_global_counts_when_another_function_reads_it() {
        let cx = ctx(SAMPLE);
        let out = one(&cx, "SAVE");
        lines_in(
            &out,
            &[
                "GLOBALS  2 rows: 2 globals changed here and read by another function",
                // ADD writes its ByRef parameter; READER reads $LIST.
                "67  through ByRef parameter 1 of ADD($LIST, $ID)   [read in 1 other place, 1 line]",
                // READER, ACT and OUTER read $SEEN.
                "68  $SEEN = 1   [read in 3 other places, 3 lines]",
                "left out: it changes 1 global that no other function reads: $LONELY",
            ],
        );
        assert!(!out.contains("$LONELY = 2"), "{out}");
        // $BTN takes a control and ACT reads it; nobody else reads $WIN.
        lines_in(
            &one(&cx, "BUILD"),
            &[
                "GLOBALS  no row; 1 global takes a window or control made here and is read by \
                 another function (see SCREEN): $BTN",
                "left out: it changes 1 global that no other function reads: $WIN",
            ],
        );
    }

    #[test]
    fn the_screen_rows_name_the_control() {
        let cx = ctx(SAMPLE);
        lines_in(
            &one(&cx, "BUILD"),
            &[
                "SCREEN  3 rows, and 1 control",
                "95  makes a window   $WIN  \"Tool\"",
                // -1: the control made last.
                "97  SetTip           -1  \"Starts it\"   [the Button made at 96 ($BTN)]",
                "99  shows the window $WIN   [GUI \"Tool\", made 95 here]",
                "makes 1 control (96): Button 1",
                "not listed: 1 call that only style what was made (font, colour, size) or hold \
                 back drawing",
            ],
        );
        lines_in(
            &one(&cx, "ACT"),
            &[
                "SCREEN  2 rows",
                "105  SetData          $BTN  \"kept\"   [Button T(\"Go\"), made 96 in BUILD]",
                "109  SetData          $NEVER  \"lost\"   [no control: this global never gets a value]",
            ],
        );
        // GUISetState without a window: the one made last.
        lines_in(
            &one(&cx, "ASK"),
            &[
                "SCREEN  3 rows, and 3 controls",
                "75  makes a window   $D  $TITLE",
                "79  shows the window   [the window made at 75 ($D)]",
                "91  deletes the window $D   [GUI $TITLE, made 75 here]",
                "makes 3 controls (76-78): Button 2, Label 1",
            ],
        );
    }

    #[test]
    fn a_question_with_the_lines_each_answer_takes() {
        let cx = ctx(SAMPLE);
        let out = one(&cx, "ACT");
        lines_in(
            &out,
            &[
                "ASKS  3 rows",
                // ASK shows its parameter in a label of its own window and
                // waits; the text is read through T.
                "102  asks  ASK  text of a Label: \"Delete it?\" (T)",
                "when it = 1: 103; otherwise: Else 105",
                "107  asks  ASK  text of a Label: \"Again?\"",
                // `Or` does not call its right side when the left is true.
                "only when what stands before `Or` in line 107 is false",
                // 4 + 32: Yes and No, the question icon; nobody takes the answer.
                "108  says  MsgBox  title: \"Sure?\"; text: \"Really?\"",
                "flag 36: buttons Yes (6), No (7), question icon",
                "ASK (74-93) gives back:",
                "0    at 80",
                "1    at 84 under `Case $YES` [$YES: Button \"Yes\"]",
                "2    at 87 under `Case $NO` [$NO: Button \"No\"]",
                "OTHER  1 row",
                "107  ends the program: If $SEEN Or ASK(\"Again?\") Then Exit",
                "totals: FILES 1, INI/TXT 0, GLOBALS 0, SCREEN 2, ASKS 3, OTHER 1",
            ],
        );
        let mut list = String::new();
        effects(
            &cx,
            "",
            &Opts {
                dialogs: true,
                ..Opts::default()
            },
            &mut list,
        );
        lines_in(
            &list,
            &[
                "ASK (74-93)  shows $TEXT (text of a Label), $TITLE (title of the window)  in a \
                 window of its own; 2 calls",
                "1 function shows a text of the caller and waits for the user.",
                "A text is read through these (they give back their one parameter, or what a \
                 table holds under it): T",
            ],
        );
    }

    #[test]
    fn what_the_library_does_with_a_file_and_may_ask() {
        let cx = ctx(SAMPLE);
        let out = one(&cx, "MAKE");
        lines_in(
            &out,
            &[
                "FILES  3 rows: 2 write, 1 open xml",
                "112  write          <$FILE>",
                "_XMLCREATEFILE gets it as $STRPATH and does:",
                "exists? 21",
                "copy 25 to <$FILE>.bak [overwrites]   under 22 `If $FE And Not $FOVERWRITE Then` \
                 > 24 `If $RETVAL = 1 Then`",
                "write 34 [the object's .save]",
                // _XMLCREATEFILE never writes the global that holds the name
                // of the open file, as _XMLFILEOPEN does in line 7.
                "113  write          the XML document made at 112, saved under the name of the \
                 file opened before: _XMLCREATEFILE sets no file name",
                "1 change saved into it (113): 1 _XMLCREATECHILDNODE",
                "114  open xml       <$FILE>",
                "1 change saved into it (115): 1 _XMLCREATECHILDNODE",
                "ASKS  1 row",
                "112  may show MsgBox (inside _XMLCREATEFILE)  title: \"File Exists:\"; text: \
                 \"Click OK to overwrite file or cancel to exit.\"",
                "in _XMLCREATEFILE at 23, under 22 `If $FE And Not $FOVERWRITE Then`",
                "flag 4097: buttons OK (1), Cancel (2), system modal",
                "24: If $RETVAL = 1 Then  -> 25-26; otherwise: Else 28",
            ],
        );
        // The calls leave $VER and $IVER at -1: the boxes of lines 32 and 4
        // stand under `<> -1` and cannot come up.
        assert!(!out.contains("No version"), "{out}");
        assert!(!out.contains("Bad version"), "{out}");
    }

    #[test]
    fn none_in_words_and_what_is_not_a_function() {
        let cx = ctx(SAMPLE);
        let out = one(&cx, "NOTHING");
        lines_in(
            &out,
            &[
                "none: NOTHING itself touches no file, changes no global that another function \
                 reads, changes nothing on the screen, tells and asks the user nothing, and does \
                 not reach out of the program.",
                "It calls no function of the program.",
            ],
        );
        // T calls nothing of the program and does nothing: it is the
        // translation.
        assert!(one(&cx, "T").contains("none: T itself touches no file"));
        // A line number names the function around it.
        assert!(one(&cx, "61").starts_with("EFFECTS of SAVE (59-70)\n"));
        lines_in(
            &one(&cx, "SAV"),
            &[
                "no function `SAV` in the original.",
                "names holding it: _XMLSAVEDOC, SAVE",
            ],
        );
    }

    #[test]
    fn deep_shows_every_called_function_once() {
        let cx = ctx(SAMPLE);
        let deep = Opts {
            deep: true,
            ..Opts::default()
        };
        let out = run(&cx, "OUTER", &deep);
        lines_in(
            &out,
            &[
                "EFFECTS of OUTER (120-123) and of the 5 functions it calls, directly or further \
                 down",
                // After the Then of a one-line If: only when $SEEN is set.
                "121  calls SAVE (59-70)  [after Then, in the same line]",
                "68  $SEEN = 1   [read in 3 other places, 3 lines]",
                "62  calls PUT (49-51)  [always]",
                "50  write          the file in $H (parameter 1 of this function)",
                "64  calls WIPE (52-55)  [always; again at 65]",
                r"54  delete         <app>\data\<$NAME><$EXT>",
                "67  calls ADD (56-58)  [always]",
                "no effect of its own",
                "122  calls NOTHING (117-119)  [always]",
                "no effect of its own",
                // What a called function does with an argument counts once,
                // where it is done: 1 + 1 + 1 file rows, not 1 more for OUTER.
                "totals of the 6 functions shown: FILES 3, INI/TXT 3, GLOBALS 2, SCREEN 0, ASKS \
                 0, OTHER 0",
            ],
        );
        assert_eq!(out.matches("calls WIPE").count(), 1, "{out}");
        // One call deep: SAVE is shown, what it calls is named only.
        let out = run(
            &cx,
            "OUTER",
            &Opts {
                depth: Some(1),
                ..Opts::default()
            },
        );
        lines_in(
            &out,
            &[
                "121  calls SAVE (59-70)  [after Then, in the same line]",
                "62  calls PUT (49-51)  [always]  - not walked into (--depth); 0 functions below \
                 it",
                "totals of the 3 functions shown: FILES 1, INI/TXT 2, GLOBALS 2, SCREEN 0, ASKS \
                 0, OTHER 0",
                "3 calls not walked into: give a larger --depth, or --deep for all",
            ],
        );
        // A function called twice is walked into at its first call.
        let out = run(&cx, "ACT", &deep);
        lines_in(
            &out,
            &[
                "102  calls ASK (74-93)  [always; again at 107]",
                "makes 3 controls (76-78): Button 2, Label 1",
                "totals of the 3 functions shown: FILES 1, INI/TXT 0, GLOBALS 0, SCREEN 8, ASKS \
                 3, OTHER 1",
            ],
        );
    }

    /// Known answers of the real original, when it is on this machine.
    #[test]
    fn effects_in_the_real_original() {
        let Some(cx) = real() else {
            return;
        };
        // The settings file: 49 lines from 55057 to 55105, less the `For`
        // and the `Next` around the users.
        let out = one(&cx, "INISAVE");
        lines_in(
            &out,
            &[
                "EFFECTS of INISAVE (55055-55107)",
                r"55056  write          <app>\AssetEditor.ini   [erases what was there, no encoding flag]",
                "47 writes through $FILE (55057-55105); closed 55106",
                "INI/TXT  47 rows",
                "55057  lang_gui=<$G_LANG>",
                "55067  use_cache=1",
            ],
        );
        // Where an object file is looked for.
        lines_in(
            &one(&cx, "FILENAMEFROMID"),
            &[
                "48389  exists?        <$ID>",
                r"48392  list           <app>\EditorFiles\_tAll\<$ID> *",
            ],
        );
        // GT hands its text to GUI_TRANSLATE, which looks it up: no effect.
        lines_in(
            &one(&cx, "GT"),
            &[
                "EFFECTS of GT (51888-51890)",
                "51889  GUI_TRANSLATE                nothing; calls nothing   [always]",
                "none: GT itself touches no file, changes no global that another function reads, \
                 changes nothing on the screen, tells and asks the user nothing, and does not \
                 reach out of the program.",
                "Below it: the 1 function it calls, directly or further down, does none of this \
                 either.",
            ],
        );
        // The four nodes of 59230-59235 go into the file opened at 59223;
        // the library asks before it overwrites a file.
        let out = one(&cx, "SAVESHIPYARDS");
        lines_in(
            &out,
            &[
                "59218  delete         <$ASSETFILE>",
                "59219  write          <$ASSETFILE>",
                "59223  open xml       <$ASSETFILE>",
                "4 changes saved into it (59230-59235): 3 _XMLCREATECHILDNODE, 1 \
                 _XMLCREATECHILDWATTR",
                "in _XMLCREATEFILE at 36162, under 36161 `If $FE And Not $FOVERWRITE Then`",
                "flag 4097: buttons OK (1), Cancel (2), system modal",
                "36163: If $RETVAL = 1 Then  -> 36164-36166; otherwise: Else 36168-36170",
            ],
        );
        assert!(!out.contains("Failed to create object"), "{out}");
        // A question of the program with the branch of each answer.
        lines_in(
            &one(&cx, "ASKOVERWRITE"),
            &[
                r"61278  exists?        <app>\new_mods\<SORTER()><$MODNAME>",
                "61279  asks  YESNO  text of a Label: \"Mod exists. Overwrite?\" (GUI_TRANSLATE)",
                "the answer is kept in $CANCEL_JOB",
                "61281: If $CANCEL_JOB = $ANSYES Then  -> 61282-61286; otherwise: on at 61287",
                "61288: Return $CANCEL_JOB",
                "YESNO (55523-55645) gives back:",
            ],
        );
        // MODCLONE makes the mod in "<sorter>name" and writes the tag into
        // "name": 57941 hands $MODNAME on without SORTER(), 57912 with it.
        lines_in(
            &one(&cx, "MODCLONE"),
            &[
                r"remove folder 55976 of <app>\new_mods\<SORTER()><$MODNAME> [with all that is in it]",
                "8 changes saved into it (57927-57934): 2 _XMLCREATECHILDNODE, 1 _XMLDELETEATTR, \
                 2 _XMLDELETENODE, 1 _XMLREPLACE, 2 _XMLSETATTRIB",
                "57941  write          through CREATEMODTAG, which gets <$MODNAME> as $PACKAGE:",
                r"write 69448 (5 writes, 69449-69457) of <app>\new_mods\<$MODNAME>\modtool.tag [mode 2, erases what was there, no encoding flag]",
            ],
        );
        // The input box splits its text at "|": one label for each part.
        let mut list = String::new();
        effects(
            &cx,
            "",
            &Opts {
                dialogs: true,
                ..Opts::default()
            },
            &mut list,
        );
        for name in [
            "YESNO (55523",
            "QUICKCHOICE (45681",
            "SHOWINFOMSG (55416",
            "GETUSERVALUE (70586",
        ] {
            assert!(
                list.lines().any(|l| l.starts_with(name)),
                "{name} in\n{list}"
            );
        }
        // A message of their own with a parameter in it is no dialog.
        for name in ["_XMLFILEOPEN (", "_XMLCREATEFILE (", "MODGETGUID ("] {
            assert!(
                !list.lines().any(|l| l.starts_with(name)),
                "{name} in\n{list}"
            );
        }
        assert!(
            list.contains("holds under it): GT, GUI_TRANSLATE"),
            "{list}"
        );
    }
}
