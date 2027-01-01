# modtool-research

A command-line tool for the port of Anno 1800 ModTool 5.5. It answers, in one
command each, the questions that were answered by hand with `sed` and `grep`:
what does a function of the original do, who calls it, can it run at all,
where is a global written, what mod XML does the original write, and where do
the Rust sources cite which lines of the original.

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

### `about <word | line> [--no-names]`

Everything about a name on one screen: a function (range, parameters, callers,
callees), a global (declaration with its first value, writers, readers), a GUI
control variable (the line that creates it, its text and position), string
literals holding the word, the port, the docs (`DIFFERENCES.md` first).

```
> modtool_research about OUTPUTBUILDMENU
FUNCTION OUTPUTBUILDMENU  54533-54612  80 lines
  parameters: $OUTFILE, $GUID, $CHAINGUID = ""
  callers: 3 calls, from 3 places (`callers OUTPUTBUILDMENU`)
  callees (1 own): FILENAMEWILD
PORT: 9 citations point into 54533-54612, 0 rows of the port's data name it; ~12 more lines name it without a line number
  crates/modtool-features/src/buildmenu/rows.rs:158: /// `OUTPUTBUILDMENU($OUTFILE, $GUID, $CHAINGUID = "")` (54533–54612).
  ~ crates/modtool-features/src/export/outputs.rs:425: // 3. OUTPUTBUILDMENU.
DOCS: 0 lines hold the name as the original writes it, 3 more give a line number of it without the name
  docs/DIFFERENCES.md:106: [54533-54612] - Factory: an unchanged factory with several chains ...
```

The port part has three kinds of lines. First what points at the lines of the
thing: a comment with a line number of it, or a row of the port's data (see
`cover`). Then, marked `~`, what only names it: the name written as the
original writes it, in capitals, in a comment or a text (for a variable: with
its `$`). `--no-names` leaves the `~` lines out. Last, counted and not listed,
the lines that hold the same letters in small or mixed case or in the code
itself: those are plain words. `about STATUS` has 1 citation, 1 `~` line and
147 lines with `log.status(..)` and the like; `about GT` must not count
`&gt;`.

```
> modtool_research about 54603
LINE 54603 is in OUTPUTBUILDMENU  54533-54612  (80 lines)
 >54603: $LINE = "<ModOp Type=""remove"" GUID=" & "'" & $MENUID & "'" & " Path=""" & $XPATH & ...
PORT: 4 citations cover line 54603 (narrowest first): 1 comment gives the number, 3 comments give a range around it, 0 rows of the port's data name it
  cited as 54603 at crates/modtool-features/src/buildmenu/rows.rs:265: /// it. The port writes the remove ModOp ...
  inside the cited range 54533-54612 at crates/modtool-features/src/buildmenu/rows.rs:158: /// `OUTPUTBUILDMENU(...)` (54533–54612).
DOCS: 0 lines hold 54603, 3 hold a range around it
  inside the range 54533-54612 at docs/DIFFERENCES.md:106: - Factory: an unchanged factory ...
```

For a line, three things count as the port pointing at it: a comment that
gives its number, a comment that gives a range around it (`inside the cited
range A-B at file:line`), and a row of the port's data that names it (`table
row at file:line`, see `cover`). The docs are read the same way: the number
itself, or a range that holds it.

When nothing covers the line, the answer says what is next to it: the block
the line stands in when the line that opens that block is cited (a comment on
an `If` line often means what stands under it), and the nearest cited lines
above and below in the same function.

```
> modtool_research about 42941
LINE 42941 is in _STARTUP  42903-43082  (180 lines)
 >42941: SHOWINFOMSG("", "Anno 1800 ModTool" & @CRLF & @CRLF & GUI_TRANSLATE("Mod folder not found. ...
PORT: 0 citations cover line 42941: no comment gives the number or a range around it, and no row of the port's data names it
  it stands under 42939 `If Not FileExists($GGANNOPATH & "\mods") Then` (block 42939-42942), and that line is cited: crates/modtool-gui/src/program/startup.rs:138 [42939]
  the nearest cited lines in _STARTUP:
    42939 (2 lines above): crates/modtool-gui/src/program/startup.rs:138 [42939]
    42944 (3 lines below): crates/modtool-gui/src/program/resources.rs:176 [42944]
DOCS: 0 lines hold 42941, 1 holds a range around it
  inside the range 42903-43040 at docs/DIFFERENCES.md:214: - A changed game and changed mods are noticed at the start. ...
```

```
> modtool_research about BTADDSKIN
GLOBAL $BTADDSKIN
  declared 39608 in <top level>: Global $BTADDSKIN = 0
GUI CONTROL $BTADDSKIN  created 1 times
  61675 in CREATEVEHICLEGUI: GUICtrlCreateButton text="" pos=$DX + -96,$DY size=24x24
PORT: 0 citations point into 39608, 61675, 1 row of the port's data names it; ~5 more lines name it without a line number
  ~ crates/modtool-gui/src/editors/vehicle/commands.rs:212: "$BTADDSKIN" => self.pick_skins(),
  crates/modtool-gui/src/tables/vehicle.rs:164: ControlSpec { instance: "I0145", line: 61675, function: "CREATEVEHICLEGUI", kind: Kind::Button, var: "$BTAD...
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
a text or as a bare name at a place where a function is taken is marked `by
name`: the function argument of `HotKeySet`, `AdlibRegister`,
`GUIRegisterMsg`, `Call`, ... or a parameter of a function of the file that
ends in one of them (`NMAIN("mainloop")`; `reach --takers` lists them).
`by name?` is the same word as a text anywhere else (`DirRemove($APPTEMP &
"splitmods", 1)` for SPLITMODS): nothing takes a function there, and `reach`
does not count it. `callees` lists such texts apart (`not counted`).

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

**Counting calls.** `callers` is the sure way to count how often something is
called: it reads statements, so a call is the word alone before `(`. It works
for the built-ins of AutoIt too (`Run`, `FileDelete`, `MsgBox`, ...), in the
library part and in the program's own code, counted apart. `where "Run("`
counts lines of text instead: it also finds `NRUN(`, `SHOWFIRSTRUN(` and the
word inside a text, 16 lines for 7 calls.

```
> modtool_research callers Run
Run is no function of the file: a built-in of AutoIt. 7 real calls: 5 in the program's own code (from line 38141), 2 in library code
43037  _STARTUP                     Run($APPBIN & "CreateCache.exe -c", $APPBIN, "", $G_SHOWMODE)
43749  ENSUREWATCHDOG               Run($APPBIN & "WatchDog.exe " & $G_LANG_NAMES[$G_LANG], $APPBIN, $G_EXT_SHOWMODE)
functions of the file whose names hold the word (other functions, not counted here): __IECOMERRORUNRECOVERABLE, NRUN, OUTPUTTRIGGERUNLOCKED, SHOWFIRSTRUN
```

```
> modtool_research callers --count Run RunWait ShellExecute SHOWFIRSTRUN
Run              7 calls: 5 in own code, 2 in library code   (a built-in)
RunWait          5 calls: 5 in own code, 0 in library code   (a built-in)
ShellExecute    19 calls: 18 in own code, 1 in library code   (a built-in)
SHOWFIRSTRUN     6 calls: 6 in own code, 0 in library code   (function 54998-55007)
```

A method of an object (`$O.Run(`) is not a call of the built-in. For a
function of the file `--count` counts the direct calls and says how many more
name it (`+ 1 by name`).

```
> modtool_research callees CREATEMOD
CREATEMOD (53064-53283) calls 24 own functions and 11 library functions
  DESATURATEGUI_ON               74559-74581 x1   at 53065
  STATUS                         53406-53412 x6   at 53075 53162 53258 53264 53271 53278
```

### `reach`, `reach --dead`, `reach <NAME>`, `reach --never`, `reach --takers`

Which functions of the original can run at all. A function is **reachable**
when a way leads to it from the top-level code (the lines outside every
function); every other function is **dead**. "Has a caller" is not "can
run": INTEGRATEMOD is called by SCANALIENFOLDER, which nothing calls.

```
> modtool_research reach
own functions (from line 38141): 779   reachable 612   dead 167 (5377 lines)
  of the dead: 124 that nothing calls, 43 that only dead functions call   (`reach --dead` lists them with the reason)
library functions: 2690   reachable 326   dead 2364
A WAY IS
   14929  a call `NAME(`
       4  the bare name of a function used as a value
      41  a name in a text where a function is taken: by a built-in that runs it (AdlibRegister 1, DllCallbackRegister 17, GUIRegisterMsg 10, HotKeySet 2, ObjEvent 4), or by a parameter or variable of the file that ends in one (7). `reach --takers` lists what takes a function.
NOT A WAY
     207  a text that only equals a name (`callers` marks it "by name?")
       1  a name handed to AdlibUnRegister, OnAutoItExitUnRegister, IsFunc, FuncName: they do not run it
REACHABLE ONLY BEHIND A CONDITION THAT IS NEVER TRUE: none
  (5 calls in reachable code never run for such a reason; `reach --never` lists them.)
TEXTS THAT EQUAL THE NAME OF A DEAD FUNCTION: 3 places for own functions, 179 for library functions
  74382  SPLITMODS                in SPLITMODS                DirRemove($APPTEMP & "splitmods", 1)   [handed to DirRemove, which takes no function]
NAMES THAT ARE NOT IN THE TEXT: 5 places (UNSURE: what runs through them cannot be read)
  38265  NMAIN                    Local $FN = DllStructGetData($S, 1)
         the value given to $FN (NMAIN hands $FN to Call (38266)) comes out of DllStructGetData(..)
```

```
> modtool_research reach --dead
DEAD: 167 of the 779 own functions (5377 lines). No way leads to them from the top-level code.
range        lines cited  name                         why
43360-43410     51    51  FIXMODTAGS                   nothing calls it
48065-48103     39     0  SCANALIENFOLDER              nothing calls it
48104-48198     95     0  INTEGRATEMOD                 called only from SCANALIENFOLDER (48099), which nothing calls
48199-48225     27     0  INTEGRATEGETTARGETFOLDER     called only from INTEGRATEMOD (48184), which is called only from SCANALIENFOLDER (48099), which nothing calls
74378-74392     15     0  SPLITMODS                    nothing calls it; 1 text below
9 of them have lines the port cites (106 lines in all).
```

`cited` is the number of its lines the port points at (as `cover` counts
them): a dead function with cited lines is a place where the port may carry
code for something that never ran. The column is left out when the port is
not found.

```
> modtool_research reach OUTPUTBUILDMENU
OUTPUTBUILDMENU (54533-54612, 80 lines): reachable, 5 steps from the top-level code
  top -> MAINLOOP (78572) -> _MAINLOOP (43282) -> FACTORY7_EDITOR (43289) -> SAVEFACTORY7 (72428) -> OUTPUTBUILDMENU (53492)
  78572  <top level>                  NMAIN("mainloop")   [by name: NMAIN hands $EP to Call (38261)]
  43282  MAINLOOP                     _MAINLOOP()
  43289  _MAINLOOP                    FACTORY7_EDITOR($G_LOAD_NOW)
  72428  FACTORY7_EDITOR              Local $SAVERES = SAVEFACTORY7($SAVENAME)
  53492  SAVEFACTORY7                 $MENUSTRING = OUTPUTBUILDMENU($OUTFILE, $GUID, $CHAINGUID)
  one shortest way. 3 places name it in all, 3 of them in reachable code (`callers OUTPUTBUILDMENU`).
> modtool_research reach SPLITMODS
SPLITMODS (74378-74392, 15 lines): DEAD - nothing calls it
  not counted: 74382 in SPLITMODS: `DirRemove($APPTEMP & "splitmods", 1)` - the text equals the name; handed to DirRemove, which takes no function
```

The number after each name in the chain is the line that names it. It is one
shortest way, not the only one.

**What is a way.** The start is every top-level line. From a function that
is reachable, every place in it that names another function leads on:

* a call `NAME(`;
* the bare name of a function used as a value (`HotKeySet("^k", KEYPROC1)`
  at 38282, `__ARRAY_GREATERTHAN` handed on at 5328);
* a name in a text, **only where a function is taken**:
  * as the function argument of a built-in that runs what it is handed.
    These are read, each with the argument that is the function (from the
    AutoIt help): `AdlibRegister` (1st), `Call` (1st), `DllCallbackRegister`
    (1st), `GUICtrlRegisterListViewSort` (2nd), `GUICtrlSetOnEvent` (2nd),
    `GUIRegisterMsg` (2nd), `GUISetOnEvent` (2nd), `HotKeySet` (2nd),
    `ObjEvent` (2nd: one name with `"AutoIt.Error"`, else a prefix, and
    every function whose name starts with it), `OnAutoItExitRegister` (1st),
    `TrayItemSetOnEvent` (2nd), `TraySetOnEvent` (2nd); the directive
    `#OnAutoItStartRegister`; and in the text of an `Execute` expression
    every name of a function that `(` follows. The same text at another
    argument of these (`HotKeySet("SAVE")`) is a text. `Eval` names a
    variable, never a function;
  * handed to a parameter, or given to a variable, of the file that ends in
    one of these: the function hands it to such a built-in, calls it
    (`$P(..)`), asks `IsFunc` or `FuncName` about it, or hands it on to such
    a parameter of another function; also as the default value of such a
    parameter, and as an item of an array whose elements are taken
    (`Call($HANDLERS[$I])`). This is how the callbacks of the libraries are
    covered without a list of their names: the compare function of
    `__ARRAY_MINMAXINDEX` (called as `$FUCOMPARISON(..)`), the sort callbacks
    `DllCallbackRegister($SSORT_CALLBACK, ..)` and `($SPRIVATECALLBACK, ..)`
    with their default values, `_IEERRORHANDLERREGISTER("CheckError")` at
    68419 (handed on to `ObjEvent`). And the program's own start: the last
    line `NMAIN("mainloop")` (NMAIN hands `$EP` to `Call` at 38261) and
    `NRUN("_createImageList", ..)` at 43281. `reach --takers` lists all 20
    such variables with the line that shows it.

**What is not a way.** A text that only equals the name of a function, at a
place where nothing takes a function: the name of a folder, of a field of a
structure, of a function in a DLL (207 places; `callers` marks them `by
name?`). And a name handed to `AdlibUnRegister`, `OnAutoItExitUnRegister`,
`IsFunc` or `FuncName`: they name a function and do not run it. The texts
that equal the name of a **dead** function are printed at the end of `reach`
and `reach --dead`, each with what it is handed to, so that a reader can
judge them; in the original they are three for the own code
(`"GetObjectType"` and `"FullName"` in library calls, `"splitmods"` in
`DirRemove`).

**A condition that is never true.** A function that is reached only through
a flag that never gets the needed value is still reachable here. But a call
that stands behind a condition decided by globals that only ever hold one
value never runs, and a function that has no other way is listed under
`REACHABLE ONLY BEHIND A CONDITION THAT IS NEVER TRUE` with the place, the
line that decides and the global. A global holds one value only when it is an
Enum member, when no line gives it a value (it holds `""`), or when the line
that declares it at the top level gives it a literal and no line writes it
again (what `global` prints as "no line writes it again"; a write through a
`ByRef` parameter counts as a write). Looked at are the one-line `If` a call
stands behind, every `If`, `ElseIf`, `Else`, `Case` and `While` around it (a
later branch never runs when an earlier one is always taken), and a
`Return`/`Exit` above it that always leaves. `reach --never` lists every such
call in reachable code:

```
> modtool_research reach --never
CALLS THAT NEVER RUN: 5 in reachable code (4 in own code, 1 in library code)
line 59594 is never true: `If $DLCLIST.Count <> 0 And $G_DLC_WARNING = 1 Then` - $G_DLC_WARNING is 0 (declared 39614, no line writes it again) in SAVEVEHICLE
    never runs: SHOWINFOMSG (59599), GT (59599)
line 70561 is never true: `If $_XMLVERBOSE = 1 Then SHOWINFOMSG("", "XMLGetValueFile: " & @error & " / " & @extend...` - $_XMLVERBOSE is 0 (declared 38495, no line writes it again) in _XMLGETVALUEFILE
    never runs: SHOWINFOMSG (70561)
```

In the original no function is reachable only behind such a line.

**What stays unsure**, and is printed as such (`NAMES THAT ARE NOT IN THE
TEXT`): a place where a function is taken and the source does not spell out
its name. There are five: the two `Execute` lines of the IE library (the
expression is put together; only its texts are read), `Call($FN, $L)` at
38266 (the name comes out of `DllStructGetData`; by the lines around it, it
is most likely the name a thread was started with through `NRUN`, and the
names handed to `NRUN` are read as calls by name, but the native code
between the two is not in the file), and two places where the list view
library takes an array of user functions out of its data. A function that
runs only through such a name would show as dead.

Limits: a name given to a variable counts from the line that gives it, also
when the only line that runs what the variable holds stands in a dead
function. `IsFunc`/`FuncName` are weak signs: the line only tests the value.
A function of the libraries that is dead for this program is dead here too,
though another program could call it.

### `global <NAME>`

The declaration, then the writers and the readers, by function. A write is
`$X =`, `&=`, `+=`, `-=`, `*=`, `/=` at the start of a statement (also after
the `Then` of a one-line `If`, and to an element: `$X[1] =`), `ReDim`, or a
hand-over to a `ByRef` parameter that the called function writes. A name that
a function declares `Local` or `Static`, has as a parameter, or assigns
without a global of that name existing, is that function's local variable and
is not counted (the rule of AutoIt); `Dim` in a function takes the global when
there is one.

A `Global` line inside a function is shown as a declaration and counted as a
writer too, when it gives a value or dimensions: it runs whenever the function
does, and "declaring the same variable name again will erase all array values
and reset the dimensions" (AutoIt help, keyword `Dim`). The original has two:
39820 in `_GUILISTVIEWEX_CLOSE` (the second declaration of `$AGLVEX_DATA`) and
44735 in `RECURSIVEFILESEARCH` (the only declaration of `$RFSARRAY`). `Global
$X` without a value and without dimensions changes nothing and is no writer;
at the top level a declaration runs once, at the start, and is the declaration
alone.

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

### `cover [--uncited [--reachable]] [--func NAME] [--no-names]`

How much of the original's own code the port points at with a line number.

**"cited" means that the port points at the line. It does not mean that the
line is ported, or ported correctly.**

Two kinds of line numbers are read:

* a number in a comment, alone or as a range (`cites` says which numbers
  count);
* a number in the port's data, kind **table**: the field `line: N` or
  `source_line: N` of a struct literal, and the numbers of `init_lines:
  &[..]`. The windows of the port are tables of such rows (`ControlSpec {
  instance: "I0017", line: 61523, function: "CREATEVEHICLEGUI", kind:
  Kind::Label, var: "$LBAPPTITLE", .. }`), 3,307 rows with 3,369 line
  numbers. A table row says that the control made at that line exists in the
  port, nothing about the lines between.

A third kind of evidence is weaker and marked `~`: **by name**. The
function's name stands in capitals in a comment or a text of the port, at a
place where no line number points into the function. It does not say which
lines were looked at, and a short name may be a plain word there.
`--no-names` leaves the mark, the column and the sentence about it out.

```
> modtool_research cover
COVERAGE of the original's own code (lines 38141-78572) by the line numbers the port gives
functions 779   lines in functions 38945   cited lines 20008 (51.4%): 18905 by comments, 1103 more by table rows only   never cited: 278 functions, 6824 lines
top level (globals, start-up): 1487 lines, 375 cited   read: 2716 citations in comments, 3369 line numbers in 3307 table rows, in 732 files
by name: of the 278 never cited functions, 39 are named in the port all the same.
range        lines cited    % table sites ~names  name
38199-38210     12    12  100     0     1         DICTAPPENDITEM
61510-61808    299   101   34    88     5     ~1  CREATEVEHICLEGUI
```

`cited` counts the lines a comment or a table row points at, `table` those of
them that only a table row names, `sites` the comments that cite a line of
the function, `~names` the places that only name it.

`--uncited` lists the functions nothing points at, largest first, with the
number of places that name them, and says how many of them can never run.
`--uncited --reachable` leaves those out: it is the list that matters for the
port (see `reach`).

```
> modtool_research cover --uncited --reachable
REACHABLE only: left out 158 functions that can never run (5118 lines; `reach --dead` lists them with the reason). Left: 119 functions, 1678 lines
29 of them (601 lines) have a name that starts with `_`: most likely library code kept among the program's own. Without them: 90 functions, 1077 lines
never cited, largest first:
lines  range        ~named  name
  119  39876-39994          _GUILISTVIEWEX_RETURNARRAY
   63  74315-74377          SPLITMOD
  ...
cited by table rows only: 10 functions, 252 lines, 66 of them named by a row. No comment of the port points into them: a row names a control they make, and their other lines are as open as those above.
lines  range        by row  name
  103  59690-59792      22  CREATEEXPEDITIONGUI
   28  66160-66187       8  FARMCREATEEFFECTSLIST
```

The second list (with `--uncited`, with or without `--reachable`) holds the
functions that only rows of the port's data point into: the port has their
controls in a table, and no comment says that their code was read.

`--func NAME` lists the lines of one function that only a table row names
and the line ranges nothing points at.
The own code starts after the last library function (all 2,690 functions
before line 38141 have a name that starts with `_`); `--own-from <n>` sets
another start.

### `port <FUNC> [--no-names]`

Every place of the port that points at a line of one function: the comments
by crate (file:line, the cited lines, the text of the comment line), then the
rows of the port's data, then the places that only name the function (`~`,
left out with `--no-names`), then the lines of the function nothing points
at. `cover --func` counts; this lists.

```
> modtool_research port CREATEMODTAG
PORT of CREATEMODTAG (69447-69461, 15 lines): 5 comments cite its lines in 5 files, 0 table rows name a line of it; 15 of its lines are pointed at
crates/modtool-features: 2 citations in 2 files
  src/docklands/mod.rs:155       [69447]  /// (`CREATEMODTAG` 69447).
  src/docklands/packages.rs:254  [69447]  /// `CREATEMODTAG` (69447): write `modtool.tag` with the content type and
crates/modtool-mods: 1 citation in 1 file
  src/metadata.rs:6  [69447-69461]  //! * `CREATEMODTAG` (5.5 lines 69447–69461) writes
BY NAME ONLY (~): 10 places hold the name where no line number points into the function
  ~ crates/modtool-mods/src/metadata.rs:65: /// Render `modtool.tag` exactly in the format written by `CREATEMODTAG`:
NOT CITED: none - every line of the function is pointed at
```

```
> modtool_research port CREATEGUIDMGR --no-names
TABLE ROWS (a line number in the port's data, `line: N`): 14
  crates/modtool-gui/src/tables/guid_manager.rs:18  [67859]  WindowSpec  (function CREATEGUIDMGR)
  crates/modtool-gui/src/tables/guid_manager.rs:43  [67877]  ControlSpec $BTCHANGEGUID Button "Change selected GUID"  (function CREATEGUIDMGR)
```

### `cites [--bad] [--all] [--skipped] [--tables]`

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

`--tables` checks the line numbers that stand in the port's data (see
`cover`): the rows by type of the literal and by file, and every row whose
`line` lies outside the function the row names, or holds a number outside the
original. The lines that set a control up later (`init_lines`) may stand in
another function. A literal whose number is no line of the original's own
code and that names no function of it (the made-up rows of tests: `line: 1,
function: "TEST_X"`) is left out and counted.

```
> modtool_research cites --tables
3307 rows of the port's data name 3369 lines of the original (`line: N`, `source_line: N`, `init_lines: &[..]` in a struct literal); 0 flagged
15 more literals have a number that is no such line (made-up rows, as tests write them): left out.
 rows in tests  type of the literal
 3078        0  ControlSpec
  167        3  MenuItemSpec
   22        1  MenuSpec
   40        0  WindowSpec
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

`where` compares text, without regard to case and anywhere in a line. It is
not the way to count calls: `where "Run("` gives 16 lines, among them
`NRUN(`, `SHOWFIRSTRUN(` and texts. When the text is a name and `(`, the
answer says so and gives the real number (`callers Run`, `callers --count
Run`).

### `effects <FUNC | line> [--deep] [--depth N]`

What a function does, in six blocks, every row with its line. A block that
has no row is not printed; a function that has none at all gets `none` in
words. A line number can stand for the name: it means the function around
that line.

| block | rows |
|-------|------|
| `FILES` | every file or folder the function reads, writes, copies, moves, deletes, lists, looks for, runs or opens in the browser, with the verb, the path, and the line as written |
| `INI/TXT` | the lines it writes into a file through a handle or a file name (grouped by file), `IniWrite`/`IniRead`/`IniDelete` with section and key, registry reads and writes, and what a settings reader looks for (`looks for "lang_gui=" -> sets $G_LANG`) |
| `GLOBALS` | globals it changes, by assignment or through a `ByRef` parameter, that some other function reads |
| `SCREEN` | controls it changes (`SetData`, `SetState`, `SetImage`, `SetTip`, `Delete`, list rows), windows it makes, shows, hides or deletes, and how many controls of which kind it makes |
| `ASKS` | every message and question: `MsgBox`, `InputBox`, the file dialogs, and the program's own dialogs (`YESNO`, `SHOWINFOMSG`, `QUICKCHOICE`, `GETUSERVALUE`, ...) with the text as written |
| `OTHER` | what ends the program or reaches out of it: `Exit`, `ProcessClose`, `HotKeySet`, `AdlibRegister`/`AdlibUnRegister`, `GUIRegisterMsg`, `OnAutoItExitRegister`, `Opt`, `ClipPut`, `EnvSet`, `Send`, `MouseClick`, `Shutdown`, `DllCall` |

After the blocks: `CALLS` (every function of the program it calls, with what
that function does itself and under which condition the call stands), the
totals, and how many of the functions below it do something.

```
> modtool_research effects CREATEMODTAG
EFFECTS of CREATEMODTAG (69447-69461)
FILES  2 rows: 1 write, 1 open xml
  69448  write          <app>\new_mods\<$PACKAGE>\modtool.tag   [mode 2, erases what was there, no encoding flag]
                        $HFILEOPEN = FileOpen(@ScriptDir & "\new_mods\" & $PACKAGE & "\modtool.tag", $FO_OVERWRITE)
                        5 writes through $HFILEOPEN (69449-69457); closed 69460
  69453  open xml       <app>\new_mods\<$PACKAGE>\data\config\export\main\asset\assets.xml
                        Local $GUIDS_USED = _XMLGETVALUEFILE($FNAME, "//Standard/GUID")
                        _XMLGETVALUEFILE gets it as $FILE and does:
                          open xml 70559
  read with: $FNAME from line 69452 (the line that gives it its value there)
INI/TXT  5 rows
  in <app>\new_mods\<$PACKAGE>\modtool.tag  (through $HFILEOPEN, opened 69448)
  69449  [ModTool]
  69450  <$MODTYPE>
  69451  
  69454  GUIDs used:
  69457  <$GUIDS_USED[$T]>
CALLS  1 function of the program, 384 more below them; what each does itself:
  69453  _XMLGETVALUEFILE             FILES 3, ASKS 1; 385 functions below it   [always]
totals: FILES 2, INI/TXT 5, GLOBALS 0, SCREEN 0, ASKS 0, OTHER 0
```

**Paths.** A path is put together from what the source fixes: texts,
`@ScriptDir` (shown as `<app>`), constants, globals that no line writes again
after their declaration or that have one assignment in the whole file
(`$APPSOURCE`, `$GGTARGET`), and locals with one assignment that reaches the
line. What is not fixed stays open in pointed brackets: `<$PACKAGE>` is the
parameter, `<SORTER()>` a call, `<$X [in F]>` a variable of the called
function `F`, `<$P [changed at 12]>` a parameter that line 12 may have
changed before. `read with:` under the block says which value was taken from
which line, so that it can be checked. Nothing is guessed: a variable with
two assignments that can both reach the line stays open.

**What a called function does with the path.** When a path, or a part of
one, is handed to a function, the rows under `F gets it as $P and does:`
list what `F` and the functions it calls do with that parameter, three calls
deep, each with its line and the condition it stands under. Defaults of the
`Func` line are filled in, and `If $P = Default Then $P = ...` is read as
what it is. `through F, which gets X as $P:` heads the rows when the
argument is only a part of several paths. That is how this shows up:

```
> modtool_research effects MODCLONE
  57912  remove folder  through CREATEMODROOT, which gets <app>\new_mods as $FOLDER:
                          remove folder 55976 of <app>\new_mods\<SORTER()><$MODNAME> [with all that is in it]
  ...
  57941  write          through CREATEMODTAG, which gets <$MODNAME> as $PACKAGE:
                          write 69448 (5 writes, 69449-69457) of <app>\new_mods\<$MODNAME>\modtool.tag [mode 2, erases what was there, no encoding flag]
```

The mod is made in `new_mods\<SORTER()><$MODNAME>` and its tag file is
written into `new_mods\<$MODNAME>`: line 57941 hands the name on without
`SORTER()`, the three other calls of `CREATEMODTAG` (58135, 69237, 70234)
with it.

**XML documents.** The XML library of the original keeps one open document.
`_XMLFILEOPEN(file)` opens it, and the calls that change it
(`_XMLCREATECHILDNODE`, `_XMLDELETENODE`, ...) save it at once. Each such
call is counted under the `open xml` row of the file that is open at that
line (`4 changes saved into it (59230-59235)`); before the first open of
the function it is `the XML document that is open when this function is
called`. `_XMLCREATEFILE` writes a file but does not set the name of the
open document: changes after it, without an `_XMLFILEOPEN`, are listed as
saved `under the name of the file opened before`.

**Globals.** Only globals that another function reads are rows; the others
are counted in `left out:`. A global that takes a window or a control made
here stands in `SCREEN`.

**Screen.** `-1` is resolved to the control made last, a global to the
control it holds with kind, text and maker (`[Button T("Go"), made 96 in
BUILD]`). A global that never gets a control says so (`[no control: this
global is only ever 0 (39671)]`): such a line does nothing. Calls that only
style what was made (font, colour, size) or hold back drawing are counted,
not listed.

**Asks.** `says` is a message, `asks` a question whose answer the function
uses, `may show` a message inside a library function that the call can
reach (conditions that the arguments of the call rule out are left away).
For `MsgBox` the flag is spelled out (`flag 4097: buttons OK (1), Cancel
(2), system modal`; the numbers are what `MsgBox` returns). For a question
the lines that test the answer follow, each with the lines its branch runs
and where the other answers go on, and for a dialog of the program the
values it can give back with the Case that gives each:

```
> modtool_research effects ASKOVERWRITE
ASKS  1 row
  61279  asks  YESNO  text of a Label: "Mod exists. Overwrite?" (GUI_TRANSLATE)
                the answer is kept in $CANCEL_JOB
                  61281: If $CANCEL_JOB = $ANSYES Then  -> 61282-61286; otherwise: on at 61287
                  61288: Return $CANCEL_JOB
  YESNO (55523-55645) gives back:
    0    at 55527; 55603 under `If ISPRESSED("1b") Then`; 55630 under `Case $GUI_EVENT_SECONDARYUP, $_CANCEL` [$_CANCEL: Button via _GUICTRLCREATEBUTTONTIP]
    1    at 55608 under `ElseIf ISPRESSED("0d") Then`; ...; 55633 under `Case $_YES` [$_YES: Button via _GUICTRLCREATEBUTTONTIP]
    2    at 55623 under `ElseIf ISPRESSED("4e") Then`; 55636 under `Case $_NO` [$_NO: Button via _GUICTRLCREATEBUTTONTIP]
```

The translation call around a text (`GT`, `GUI_TRANSLATE`) is taken off and
named behind it.

**`--deep`** prints the same for every function the function calls, to the
end, each once, indented by depth, under a line that says where the call
stands: `[always]`, ``[under 61278 `If ...`]``, `[after Then, in the same line]`,
`[in the loop of L ..., which may run no time]`, with `again at L` for
further calls and `line L may leave first` when a `Return` or `Exit` stands
before it. The last line sums the blocks of all functions shown; what a
called function does with an argument counts once, where it is done.
**`--depth N`** goes N calls deep and names what it did not walk into. Every dialog of the original reaches
about 385 functions through its keyboard check, so `--deep` on a function
that shows one is long: `--depth 1` or `2` is the usual choice.

`effects --dialogs` lists the functions the ASKS block reads as a message or
a question: the ones that show a parameter in a window of their own (or
hand it to such a function) and wait, with what they give back.

What it does not do:

* Follow a path through a called function by anything but the parameter's
  name: a function that takes a path apart (`_PATHSPLIT`) and builds
  another from the parts shows the new path with open parts.
* Judge conditions. A row under `If` says so; whether the condition can be
  true is not decided, apart from the defaults of library functions.
* Follow a value through a global that is assigned more than once, or
  through an array element.
* Know a library function it has no table row for: the file, screen and
  message built-ins of AutoIt and the UDF functions the original uses are
  listed in `src/effects.rs`; an unknown library call is not a row.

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

The function around a line; every block around the line; the read of the
message before it, every line on the way that uses the message (`*` marks
those that may leave), and every `Case` of the `Select`/`Switch` blocks around
the line up to it, each judged at message 0.

**Blocks.** Under `BLOCKS around the line` stands every block the line is in,
outermost first, one line each with the block's own line number, its text and
the line that closes it: `If`, `For`, `While`, `Do`, `With`, `Select`,
`Switch`. When the line stands in a later branch of a block, that branch
follows on a line of its own, moved in: the `ElseIf`, `Else` or `Case` with
its number in the block and the lines it runs. This works for every function,
also one that reads no message, and for the start-up code.

```
> modtool_research at 69131
69131: SHOWINFOMSG("", GUI_TRANSLATE("Trigger assigned."), 1000, $COL_GREEN, 0)
in CREATEDOCKLANDSGUI 68911-69253: Func CREATEDOCKLANDSGUI()
BLOCKS around the line, outermost first (each with its own line; `..` the line that closes it):
  69071  While 1                                                      .. 69252
  69091  Select                                                       .. 69251
  69124      Case $NMSG = $GUI_EVENT_PRIMARYUP                        case 2 of 20, runs 69125-69142
  69125  If $DRAGOBJ <> + -1 Then                                     .. 69141
  69127  If IsArray($ACUR) Then                                       .. 69140
  69128  For $Z = 0 To 19                                             .. 69139
  69129  If $ACUR[4] = $BTDOCKLANDTRADERGOODS[$Z] Then                .. 69138
```

A line that opens a block is the last row (`<- the line: it opens this
block`); a line under no block says `none - it runs whenever the function
gets as far as it`. A one-line `If ... Then statement` opens no block: its
condition stands in the line itself.

**A line outside every function** runs once, when the program starts. The
answer says which statement of the start-up code it is and shows the
top-level lines round it, with the functions that lie between them:

```
> modtool_research at 38234
38234: Global $__TEMPLATES_PUBLIC[64] =["PowerplantBuilding", "PublicServiceBuilding", ...
outside every function (top level): it runs once, when the program starts - statement 47 of the 1487 top-level statements of the program's own code (lines 38141-78572)
the top-level lines round it:
   38233: Global $__TEMPLATES_VEHICLES[64] =["AirShip", "DivingBellShip", "TradeShip", ...
 > 38234: Global $__TEMPLATES_PUBLIC[64] =["PowerplantBuilding", "PublicServiceBuilding", ...
   38235: Local $__NDLL = @AutoItX64 ? "bin\au3_mt64.dll" : "bin\au3_mt.dll"
BLOCKS around the line: none - no condition and no loop stands around it
```

**The message.** Below the blocks: the read before the line, the way message
0 takes to it, and the Cases of the `Select`/`Switch` blocks around the line.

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
| `functions` | NAME, first line, last line, direct calls, places that name it as a text for a call by name (`HotKeySet`, `GUIRegisterMsg`, `Call`, ..., or a parameter of the file that takes a function), places that hand the bare name on as a value, places where the same word stands as a text elsewhere (`by name?`) |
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
  (`Call("SAVE" & $KIND)`, `Execute`) has no caller here. `reach` lists the
  places where that can happen (five in the original) under `NAMES THAT ARE
  NOT IN THE TEXT`.
* `reach` decides conditions only from globals that hold one value for the
  whole run. A parameter that gets the same value at every call, or a local
  variable, does not rule a call out.
* A `ByRef` write is "the called function has a line that writes the
  parameter". Whether that line runs for the values of this call is not
  judged.
* `writes` follows variables inside one function only. A value that another
  function puts into a global or into a `ByRef` parameter is shown by its
  name.
* `cover`, `port` and `cites` read line numbers: in comments and in the
  port's data. They say nothing about the code under the comment. A function
  the port handles without ever writing one of its line numbers shows as
  never cited; the `~` mark (its name stands somewhere) is the only hint, and
  a weak one.
* `effects` reads what a function can do, not what it does on a given run:
  see the list under `effects`.

## Tests

```
cargo test --offline -p modtool-research
```

The parser, the ModOp table, the citation scanner, the reader of Rust
sources (strings, comments, struct literals), the rows of the port's data and
the by-name places, the message-loop reading (`idle`, `at`), the blocks
around a line, the `ByRef` writers, the `Global` line inside a function, the
calls of built-ins, the dumps, the value and path reading, `effects`, the
texts that are calls by name (each built-in at the right and at the wrong
argument, a parameter handed to `Call`, a default value, a global, an array
of names, an `Execute` text, an `ObjEvent` prefix, a name that is not in the
text), the conditions decided by constants and `reach` (dead chains, rings,
a text that keeps nothing alive, a call behind `If $G = 1` with `Global $G =
0`) are tested on small sources written for the tests; `cover`, `port`, `about
<line>` and `cites --tables` on a small original with a small port made up
for them. Five tests check facts of the real original (function ranges, the
first line of the own code, that `If`/`For`/`Select` blocks pair up in all
3,469 functions; known rows of `effects` for eight functions; the calls of
`Run`, `RunWait` and `ShellExecute` and the writers of `$AGLVEX_DATA` and
`$RFSARRAY`; the blocks around six lines; the ways to MAINLOOP, KEYPROC1,
`_CREATEIMAGELIST` and CHECKERROR, ten functions that have callers and are
dead, the totals of `reach` and the call behind `$G_DLC_WARNING`); they are
skipped on a machine that does not have the file.
