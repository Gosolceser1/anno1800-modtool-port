# modtool-research

A command-line tool for the port of Anno 1800 ModTool 5.5. It answers, in one
command each, the questions that were answered by hand with `sed` and `grep`:
what does a function of the original do, who calls it, where is a global
written, what mod XML does the original write, and where do the Rust sources
cite which lines of the original.

It reads two things and changes nothing:

* the decompiled original (`AssetEditor.decoded.au3`, 78,572 lines, AutoIt);
* the port: `crates/**/*.rs` without `crates/viewer` and without this crate,
  and `docs/**/*.md`.

Standard library only, no dependencies. Every command takes well under a
second (measured 0.2 to 0.6 s each on the development machine). Nothing of the
original is started: the tool reads text.

## Running it

```
cargo run --offline -q -p modtool-research -- func FINDTRIGGERS
```

or the built program `target/debug/modtool_research.exe`. Without arguments it
prints the list of commands and says which original and which port it would
read.

### Where the original comes from

The decompiled source is not part of the repository. It is looked for in this
order:

1. `--source <file>`
2. the environment variable `MODTOOL_RESEARCH_SOURCE`
3. `<root>/_research/autoit/AssetEditor.decoded.au3`, then
   `<root>/_research/extracted/autoit/AssetEditor.decoded.au3`
4. the file named once with `modtool_research source <file>` (kept in
   `%TEMP%\modtool_research.source`, so it works from every worktree)

Line numbers are the line numbers of that file. They are the numbers cited in
the Rust comments: line N of `AssetEditor.decoded.au3` is number N. A numbered
copy (every line `NNNNN: text`) can be given instead and keeps its numbers.
`AssetEditor_555.decoded.au3` is another decode with other numbers (there
`OUTPUTBUILDMENU` starts at 54519, not 54533): do not use it with this port.

The port is the workspace around the current folder, or `--root <dir>`.

## Commands

Names are matched without regard to case. `--max <n>` changes how many rows a
list shows.

### `about <word | line>`

Everything about a name on one screen: a function (range, parameters, callers,
callees), a global (declaration with its first value, writers, readers), a GUI
control variable (the line that creates it, its text and position), string
literals holding the word, the Rust lines that name it or cite its lines, the
docs (`DIFFERENCES.md` first).

```
> modtool_research about OUTPUTBUILDMENU
FUNCTION OUTPUTBUILDMENU  54533-54612  80 lines
  parameters: $OUTFILE, $GUID, $CHAINGUID = ""
  callers: 3 calls, from 3 places (`callers OUTPUTBUILDMENU`)
  callees (1 own): FILENAMEWILD
PORT: 20 Rust lines (15 name it, 9 citations point into 54533-54612)
```

```
> modtool_research about 54603
LINE 54603 is in OUTPUTBUILDMENU  54533-54612  (80 lines)
 >54603: $LINE = "<ModOp Type=""remove"" GUID=" & "'" & $MENUID & "'" & " Path=""" & $XPATH & ...
PORT: 4 citations cover line 54603 (narrowest first)
  crates/modtool-features/src/buildmenu/rows.rs:264: [54603] /// it. The port writes the remove ModOp ...
```

```
> modtool_research about BTADDSKIN
GLOBAL $BTADDSKIN
  declared 39608 in <top level>: Global $BTADDSKIN = 0
GUI CONTROL $BTADDSKIN  created 1 times
  61675 in CREATEVEHICLEGUI: GUICtrlCreateButton text="" pos=$DX + -96,$DY size=24x24
```

### `func <NAME> [--full]`

The function as an outline: only the lines that do something an outline
should show, under the conditions they stand in. The tag at the end says
what: `call` (another function of the program), `file`, `xml` (the XML
library), `gui` (a control or window is made), `ask` (MsgBox and the like),
`run`, `net`, `set $NAME` (a global is written), `on NAME` (a function is
registered by name), `modop ...` (a ModOp is written, with its Type, GUID and
Path). `--full` prints the numbered source.

```
> modtool_research func XMLSAVESHIPYARDS
59173-59214  Func XMLSAVESHIPYARDS($ASSETFILE)  [42 lines]
59197 If _XMLFILEOPEN($ASSETFILE) = + -1 Then  [xml]
59198   SHOWINFOMSG("", "error: xmlsaveshipyards: " & $ASSETFILE)  [call]
59203 _XMLCREATECHILDWATTR("//ModOps", "ModOp", $ARRATTR, $ARRVALS)  [xml, modop Type=add GUID={$IYARD} Path=/Values/Shipyard/AssemblyOptions]
```

The outline is not a tenth of the function: this program calls one of its own
functions in about every eighth line. Measured on every fourth function, the
outline has 40 % of the lines.

### `callers <NAME>` and `callees <NAME>`

With line numbers and the function each call stands in. A name handed over as
a text or as a bare name (`HotKeySet`, `AdlibRegister`, `GUICtrlSetOnEvent`,
`GUIRegisterMsg`, `Call`, ...) is marked `by name`; `by name?` is the same
word as a text somewhere else, which may or may not mean the function.

```
> modtool_research callers MENUSUSING
MENUSUSING (47590-47623): 3 calls, from 3 places
51014  LOADFACTORYXML_INTERNAL      call       $VAL = MENUSUSING($GUID)
51602  LOADFARMXML_INTERNAL         call       $VAL = MENUSUSING($VAL)
```

```
> modtool_research callers KEYPROC1
KEYPROC1 (43143-43146): 0 calls, 1 by name, from 1 places
38282  <top level>                  by name (HotKeySet) HotKeySet("^k", KEYPROC1)
```

```
> modtool_research callees CREATEMOD
CREATEMOD (53064-53283) calls 24 own functions and 11 library functions
  DESATURATEGUI_ON               74559-74581 x1   at 53065
  STATUS                         53406-53412 x6   at 53075 53162 53258 53264 53271 53278
```

### `global <NAME>`

The declaration, then the writers and the readers, by function. A write is
`$X =`, `&=`, `+=`, `-=`, `*=`, `/=` at the start of a statement (also after
the `Then` of a one-line `If`, and to an element: `$X[1] =`), `ReDim`, or a
hand-over to a `ByRef` parameter that the called function writes. A name that
a function declares `Local` or `Static`, has as a parameter, or assigns
without a global of that name existing, is that function's local variable and
is not counted (the rule of AutoIt); `Dim` in a function takes the global when
there is one.

```
> modtool_research global G_USEDGUIDS
GLOBAL $G_USEDGUIDS
  declared 39283 in <top level>: Global $G_USEDGUIDS[1]
WRITERS: 7 lines in 6 places, all through a ByRef parameter
  RELEASEUNUSEDGUIDS             47954
  GETUSEDGUIDSFROMCACHE          57420 57423
CHANGED THROUGH A ByRef PARAMETER: 7 lines (of 9 that hand it to a ByRef parameter)
  47954  RELEASEUNUSEDGUIDS         _ARRAYDELETE parameter 1: ByRef $AARRAY  - writes it (at 5045)
  57396  ISFREEGUID                 _ARRAYSEARCH parameter 1: Const ByRef $AARRAY  - Const ByRef: cannot write
READERS: 15 lines in 9 places
```

The block `CHANGED THROUGH A ByRef PARAMETER` lists every call that hands the
global to a `ByRef` parameter, with one of three answers:

* `writes it (at N)`: the called function has a line that assigns to the
  parameter or to an element of it, or ReDims it; N is the first such line.
  `writes it (hands it on at N to F, which writes it at M)` when it only hands
  the parameter on. The line counts as a writer. Which path through the
  called function reaches line N is not looked at: `_IEACTION` writes its
  parameter at 34933, under the action "quit" only.
* `does not write it (a reader only)`.
* `Const ByRef: cannot write`.

A constant is shown with its value: a member of an `Enum` line (counted out:
the first is 0, each next one is one more, `Step` and `= value` are followed),
a `Const`, and a global that gets a literal where it is declared and that no
line writes again.

```
> modtool_research global MAXGOODTRANSFERAMOUNTOIL
GLOBAL $MAXGOODTRANSFERAMOUNTOIL
  Enum member, declared 38817, value 2 (position 3 of 5 in: Enum $MAXGOODTRANSFERAMOUNTNORMAL, ...)
WRITERS: 0 lines in 0 places
```

```
> modtool_research global ASSETS
GLOBAL $ASSETS
  declared 39316 in <top level>: Global $ASSETS = 0
  value: 0  (no line writes it again)
WRITERS: 0 lines in 0 places
READERS: 0 lines in 0 places
every use of the name is a local: it is used in 1 function, in all of them as their own Local or parameter (INTEGRATEMOD)
```

### `writes [FUNC]`

Every place where the original writes a ModOp, with the Type exactly as it is
spelled, GUID and Path. The original does it in three ways and all three are
listed:

* as text: `<ModOp ...>` in a string (`FileWriteLine`, `$LINE =`, ...);
* as a node: `_XMLCREATECHILDWATTR("//ModOps", "ModOp", $ARRATTR, $ARRVALS)`.
  The attributes stand in the two arrays, which are followed back through the
  function: filled in one line, changed element by element, or filled
  differently in the branches of an `If`;
* as a change: `_XMLSETATTRIB` / `_XMLDELETEATTR` on a ModOp.

```
> modtool_research writes SAVEFARM
13 ModOp writes in 1 functions (only SAVEFARM): 2 as text ("<ModOp ..." in a string), 4 as a node (_XMLCREATECHILDWATTR), ...
 line  function                 written by           Type             GUID     Path     GUID and Path as written
54056  SAVEFARM                 FileWriteLine        replace          variable literal  GUID={$GUID}  Path=/
54292  SAVEFARM                 _XMLCREATECHILDWATTR Add              literal  literal  GUID=25000087  Path=/Values/WorkforceMenu/BoostableFactories  (Type at 54291)
```

Reading a row:

* `{...}` stands for what is not a literal; the column says `literal`,
  `variable`, `mixed`, or `-` when the write gives no such attribute.
* `Type at N`: the line that holds the Type text, when it is not the line of
  the call. `Type from $COMMAND`: the Type is a variable, and the row shows
  what was put into it.
* `way 2 of 7`: the write is reached with different values; each way is a row.
* `$XPATH from 54565`: a variable in the text held a literal, and was filled in.
* `NOT WRITTEN`: the names array and the values array differ in length. The
  library function returns an error then and makes no node (line 77697).

Without a function the table has all 123 writes, and below it the count for
each Type spelling:

```
Type spellings, as written (- = the write gives no Type; "" = an empty text; {..} = not a literal; ? = not found):
    40  add
    15  addNextSibling
     6  addnextSibling
```

### `cover [--uncited] [--func NAME]`

How much of the original's own code the Rust comments cite.

**"cited" means that a comment in the Rust sources points at the line. It does
not mean that the line is ported, or ported correctly.**

```
> modtool_research cover
COVERAGE of the original's own code (lines 38141-78572) by citations in Rust comments
functions 779   lines in functions 38945   cited lines 18739 (48.1%)   never cited: 284 functions, 7001 lines
38199-38210     12    11   92     1  DICTAPPENDITEM
```

`--uncited` lists the functions no comment points at, largest first.
`--func NAME` lists the line ranges of one function that no comment points at.
The own code starts after the last library function (all 2,690 functions
before line 38141 have a name that starts with `_`); `--own-from <n>` sets
another start.

### `cites [--bad] [--all] [--skipped]`

Checks the line numbers in the Rust comments. A citation is a five-digit
number, or a range of two, in a comment (`//`, `///`, `//!`, `/* */`; not in
strings) that is a line of the original's own code. A number of the library
part counts only when a function of the original is named right before it. A
number is left out when the word or sign before it makes it a value (`GUID
15000`, `= 40000`) or what follows makes it an amount (`50000 bytes`);
`--skipped` lists those with the reason.

Flagged are: a range that starts in one function and ends in another, a
reversed range, a range longer than 3000 lines, a number outside the file, and
a citation whose comment names a function that is not the function the lines
are in (unless the lines call that function).

```
> modtool_research cites --bad
2655 citations in Rust comments (955 ranges, 1700 single lines) in 347 of 726 files; 48 flagged
crates/modtool-gui/src/editors/building/load.rs:6: [50839] names LOADFARMXML (51257-51290) but the lines are in LOADFACTORYXML_INTERNAL
    /// `LOADFARMXML` (50839) and `LOADFACTORYXML` (51291); `quiet` at the start
```

### `where <text>`

The same text in the original (line and function), in the port and in the
docs; the counts first.

```
> modtool_research where Multiple triggers found
`Multiple triggers found`: original 3 lines, port 2 lines, docs 0 lines
  63447 FINDTRIGGERS: Local $RES = QUICKCHOICE(GUI_TRANSLATE("Multiple triggers found"), ...
  crates/modtool-gui/src/data/save_tools.rs:285: title: &translate(lang, "Multiple triggers found"),
```

### `idle [FUNC]`

The message loops of the original read `GUIGetMsg`, which gives 0 when nothing
happened. A `Case` that compares the message with a global that no line of
the file ever gives a value (or only 0 or "") is true at message 0, because
`0 = ""` and `0 = 0` are True in AutoIt, and a `Select` or `Switch` takes the
first true `Case`. `idle` lists those Cases: the variable and why it is dead,
whether message 0 gets to the block at all (the read of the message, the
lines in between that may leave), what the handler does, and the later Cases
that are starved by it.

```
> modtool_research idle VEHICLE_EDITOR
VEHICLE_EDITOR 73552-73861  Select 73645-73859, 38 cases
  73791  case 29: Case $NMSG = $BTRESTOREINTERVALL
         $BTRESTOREINTERVALL only ever 0 (39678)
  message 0 gets here unless one of these leaves first (between the read at 73609 and here):
    73610: If CHECKGLOBALSWITCH($NMSG) Then Return
  handler 73792: 1 line, a plain GUICtrlSet* call
  starves: nothing - no later Case can be true at message 0
```

It does not follow what a called function returns at message 0: the lines
that may leave are named, and have to be read.

### `at <line>`

The function around a line, the read of the message before it, every line on
the way that uses the message (`*` marks those that may leave), and every
`Case` of the `Select`/`Switch` blocks around the line up to it, each judged
at message 0.

```
> modtool_research at 74121
74121: Case $NMSG = $BTPUBGH
in PUBLIC_EDITOR 73862-74314: Func PUBLIC_EDITOR($EXCLUSIVE = 0)
message: $NMSG read at 73909: $NMSG = _GUIGETMSG()  [in the loop `While 1` at 73905]  <- the read before the line
--- Select 74072-74312, 37 cases; the line is in case 11
  74119  10  Case $NMSG = $BTHELPTARGETLIST
  74121  11  Case $NMSG = $BTPUBGH   <- true at message 0: $BTPUBGH never gets a value   <- the line
```

### `dump <functions | globals | calls | controls>`

Everything the tool knows of one kind, as tab-separated lines without a
header, so that it can be compared with another reading in one run. The
numbers are the ones `callers`, `global` and `about` print: the same code
counts them.

| dump | columns |
|------|---------|
| `functions` | NAME, first line, last line, direct calls, places that name it as a text for a call by name (`HotKeySet`, `GUIRegisterMsg`, `Call`, ...), places that hand the bare name on as a value, places where the same word stands as a text elsewhere (`by name?`) |
| `globals` | $NAME, declaring line (0: none), kind (`global`, `const`, `enum`, `implicit`), writer lines (assignments and ByRef writes), reader lines, the value when it is a constant, how many of the writer lines change it through a ByRef parameter, how many assign to it themselves (a line can do both: `$A[0] = _ARRAYADD($A, $V)`) |
| `calls` | CALLER (or `<top>`), line, CALLEE: one line for each direct call of a function of the file, own or library |
| `controls` | $NAME or $NAME[index] as written, creating line, creating function (or `<top>`), kind, the text argument as written |

```
> modtool_research dump globals
$G_USEDGUIDS	39283	global	7	15		7	0
$MAXGOODTRANSFERAMOUNTOIL	38817	enum	0	6	2	0	0
> modtool_research dump controls
$QLCATBTNS[$T]	46530	QUICKLOAD	Button	$SWITCHGLOBALNAMES[$T]
$ICONCHOOSERGUI	58348	CREATEICONCHOOSERGUI	GUI via GUILAYERED
```

The kind of a control is the end of the creating call (`Button` for
`GUICtrlCreateButton`, `GUI` for `GUICreate`). `Button via NAME` means that a
function of the file makes it and gives it back: every `Return` of that
function that gives more than a plain value gives a creation of that kind
(`_GUICTRLCREATEBUTTONTIP`, `GUILAYERED`). Where that cannot be told (a
library function that builds its window itself), the kind is the name of the
call. Kinds that have no text (Tab, Progress, Slider, ...) have an empty last
column. A control that no variable takes (`GUICtrlCreateLabel(...)` as a
statement of its own, 634 in the own code) has no name and is not listed.

Three of the dumps were compared with a second reading written for the
purpose (plain text matching, outside this crate): all 3,469 functions with
their direct-call counts and all 14,929 call sites, all 8,483 globals with
declaring line, direct writer lines and reader lines, and all 1,522 control
creations agree.

### `source <file>`

Remembers where the original is, for later runs from any folder.

## What it does not know

* A function called through a text that is put together at run time
  (`Call("SAVE" & $KIND)`, `Execute`) has no caller here.
* A `ByRef` write is "the called function has a line that writes the
  parameter". Whether that line runs for the values of this call is not
  judged.
* `writes` follows variables inside one function only. A value that another
  function puts into a global or into a `ByRef` parameter is shown by its
  name.
* `cover` and `cites` read comments. They say nothing about the code under
  the comment.

## Tests

```
cargo test --offline -p modtool-research
```

The parser, the ModOp table, the citation scanner, the message-loop reading
(`idle`, `at`), the `ByRef` writers and the dumps are tested on small sources
written for the tests. One test checks facts of the real original
(function ranges, the first line of the own code, that `If`/`For`/`Select`
blocks pair up in all 3,469 functions); it is skipped on a machine that does
not have the file.
