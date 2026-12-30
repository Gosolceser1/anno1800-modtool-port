#!/usr/bin/env python3
"""Generate the native form table for the remaining 50 AutoIt forms.

Output (in `crates/modtool-gui/src/`):
  * `form_data_extra.rs` -- `EXTRA_FORMS` (form ids F05..F63 except the UDF
    libraries F01-F04 and the eight forms already ported by
    `gen_form_data.py`: F11 QuickLoad, F24 Product, F31-F33 Public/Vehicle/
    Item, F36/F37 Factory/Farm, F53 GETUSERVALUE) and `form(id)`.

Inputs (read-only):
  * `_research/ui-forms/forms.json`        (form inventory: id, function, kind,
                                            variable, GUICreate fields)
  * `_research/ui-forms/translations.json` (German translation table, used to
                                            recover English words for dynamic
                                            `GUICtrlCreate*` captions)
  * `_research/autoit/AssetEditor.decoded.au3`
                                            (only to find the first `While 1`
                                            message loop line of each function;
                                            raw `props` mix creation props with
                                            runtime event-handler props)
  * `target/tmp/gui-specs/expansions_raw.json`
                                            (the previous session's simulator
                                            expansion of the 50 forms: per-form
                                            `own` instances, `extra_instances`
                                            and `form_creates`)

Shared rules (identical to `gen_form_data.py`):
  * AutoIt default/forced styles are applied later by `form::native_style` /
    `form::native_exstyle`; explicit style arguments are stored verbatim
    (`style_value` / `exstyle_value`, -1 when the source used the default).
  * Captions: English from `parse_autoit_expr_en` or the reverse German lookup,
    German from the inventory `final` translation; `text_key` is the inventory
    translation key or "" when unknown.
  * Fonts/colours/state/tooltips/images from the creation props (last one
    wins), with `GUICtrlSetBkColor` -2 = transparent, -3 = default.
  * Context menus become `MenuSpec` entries; owner = `parent.var` or
    `parent.expr`, else the last named control created before the menu.
  * `ListViewItem`, `GIF` and `Obj` instances are not emitted as
    `ControlSpec`; they are recorded in `skipped` with the reason strings the
    GUI wave needs to implement them. `Group` (`GUICtrlCreateGroup`) is a
    native control (`Kind::Group` = `BUTTON` + `BS_GROUPBOX`, no tab stop).

Extra-form specific decisions (documented in the generated header too):
  * No instance in `expansions_raw.json` has an `instance_id`. Synthetic stable
    ids `F{id}-I{n:04d}` are assigned 1-based in AutoIt creation order over the
    merged primary-window instance list (controls + menus + skipped rows). Raw
    `seq` cannot be used directly: F60 starts at seq 7, several forms have seq
    gaps, and F54's two `extra_instances` (native ComboBoxEx controls) reuse
    seq 26/27 of `own`; for F54 they are merged into `own` by source line
    (70887, 70890, between `$DB` 70882 and `$IVALUE` 70893).
  * `inventory_total` is the number of instance rows of the form in
    `expansions_raw.json` (`own` + `extra_instances`, including menu rows and
    runtime ListViewItem rows). `forms.json` has no per-form expanded instance
    total (only static call-site counters that overcount helper calls), so the
    expansion is the authoritative instance inventory; the total reconciles
    exactly: emitted controls + skipped + menu rows == inventory_total.
  * Primary window = the `form_creates` record whose `var` equals the form's
    inventory `variable` (F60 has a `$INFODLG` record before `$WORLDMAPPERGUI`).
    Unresolved width/height or exStyle (`None`, or exStyle -1 as in F23) are
    stored as 0. `color_key` = 0x00FF00FF when the resolved exStyle contains
    WS_EX_LAYERED (0x80000), else 0. `background` = 0x00DACFA7 except F23
    (`GUISetBkColor(14737568)` = 0x00E0E0A0, source line 55912).
  * Secondary windows = the distinct other `form_creates` records encountered
    while expanding the form (helper dialogs such as `$INFODLG`, `$PROGRESSGUI`,
    `$MODMANGUI`), deduplicated by (var, function, source_line), first-seen
    order. Their background is 0x00DACFA7 and color_key follows the layered
    rule above.
  * Base font / default colours: `expansions_raw.json` predates the base-state
    probe, so `BASE_STATE_RUNS` records the state at each control's creation
    as replayed from the AutoIt source's `GUISetFont`, `GUICtrlSetDefColor` and
    `GUICtrlSetDefBkColor` call order (GUISetFont(..., $G_LVFONT) resolves to
    "Bookman Old Style"; GUISetFont with no face keeps "MS Shell Dlg" 8.5).
    Each run is keyed by the raw creation `seq` where that state starts. Where
    a nested helper's `GUISwitch` lost the simulator's active-window state
    (F58 seq 90-91 after NEWMENUUPDATE, F60 seq 75-76 after SHOWINFOMSG, and
    skipped helper rows in F40/F46/F48/F51/F60) the run uses the primary
    window's state instead of the bogus nested-window state. `def_fg` is the
    initial text colour (before explicit `GUICtrlSetColor`); `def_bg` is the
    initial background for the kinds `gen_form_data.py` fills from
    `GUICtrlSetDefBkColor` (Button/Input/Edit/Combo/ListView); other kinds keep
    -3 (transparent/default) until an explicit `GUICtrlSetBkColor`.
  * Creation props: `props` in `expansions_raw.json` mix creation-time
    properties with runtime event-handler properties (the simulator executes
    each form's `While 1` body once). A prop is treated as a creation prop if
    (a) its condition list is empty or a prefix of the instance's own
    `condition` and it is not located after the instance function's first
    `While 1` line, or (b) it belongs to a function in the instance's
    `call_chain` and precedes that function's first `While 1` line, or
    (c) the instance itself was created inside a message loop (F60 seq 75-76)
    and the prop is in the same function at/after the creation line. This
    preserves creation-time branches (e.g. `If $G_BIND_TRIGGERS = 1 Then
    GUICtrlSetImage(...)`, last branch wins as in the base generator) while
    dropping event-loop state changes (e.g. `GUICtrlSetState($OK, $GUI_ENABLE)`
    inside QUICKFROMDICT's message loop).
  * Images: creation `images` plus creation-prop `GUICtrlSetImage` resolved
    images; `_GUICtrlSetPng` calls whose resolved args contain a `{APPDIR}\\res`
    filename contribute that filename (F30/F40/F42/F63). `file` falls back to
    `rel` for missing files as in `extract_ui_forms._image_summary`.

Run: `python crates/modtool-gui/tools/gen_form_data_extra.py`
"""

from __future__ import annotations

import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
UI_FORMS = ROOT / "_research" / "ui-forms"
AUTOIT_SRC = ROOT / "_research" / "autoit" / "AssetEditor.decoded.au3"
RAW_PATH = ROOT / "target" / "tmp" / "gui-specs" / "expansions_raw.json"
SRC = Path(__file__).resolve().parents[1] / "src"
TOOLS = Path(__file__).resolve().parent
if str(TOOLS) not in sys.path:
    sys.path.insert(0, str(TOOLS))

from gen_form_data import (  # noqa: E402
    BACKCOLOR,
    DEF_BKCOLOR_KINDS,
    parse_autoit_expr_en,
    rust_str,
)

# Forms generated by this script, in inventory order.
EXPECTED_IDS = [
    f"F{n:02d}"
    for n in range(5, 64)
    if n not in (11, 24, 31, 32, 33, 34, 36, 37, 53)
]
assert len(EXPECTED_IDS) == 50

# Kinds emitted as native ControlSpec.
NATIVE_KINDS = {
    "Label",
    "Button",
    "Checkbox",
    "Radio",
    "Input",
    "Edit",
    "Combo",
    "ListView",
    "Pic",
    "Updown",
    "Tab",
    "TabItem",
    "Dummy",
    "ComboBoxEx",
    "Group",
}
MENU_KINDS = ("ContextMenu", "MenuItem")
SKIP_REASONS = {
    "ListViewItem": "runtime ListViewItem row created by code, not a static control",
    "GIF": "animated GIF control not supported by native runtime yet",
    "Obj": "ActiveX/IE HTML object not used; replaced in app by native/notice",
}

# Primary-window background overrides from GUISetBkColor calls.
BACKGROUND_OVERRIDES = {
    # F23 GETUSERGUID 55912: GUISetBkColor(14737568, $DLGGETVAL).
    "F23": 14737568,
}

# Base state runs: (start_seq, pt, weight, face, def_fg, def_bg).
# Replayed from GUISetFont / GUICtrlSetDefColor / GUICtrlSetDefBkColor calls in
# each form's creation path (see module docstring). A control uses the last run
# whose start_seq <= its raw creation seq.
SHELL = "MS Shell Dlg"
BOOKMAN = "Bookman Old Style"
DEFAULT_RUN = (8.5, 400, SHELL, -1, -3)

BASE_STATE_RUNS = {
    # TITLESPLASH 43311 (no GUISetFont/GUISetBkColor in creation path).
    "F05": [(0, 8.5, 400, SHELL, -1, -3)],
    # IMPORTIMAGE 43442; GUISetBkColor($COL_BACKCOLOR) in CREATEFRAME 67734.
    "F06": [(0, 8.5, 400, SHELL, -1, -3)],
    # QUICKFROMDICT 45437; CREATEFRAME + GUISetBkColor.
    "F07": [(0, 8.5, 400, SHELL, -1, -3)],
    # FILEDLG 45621; CREATEFRAME.
    "F08": [(0, 8.5, 400, SHELL, -1, -3)],
    # QUICKCHOICE 45690; CREATEFRAME + GUISetBkColor.
    "F09": [(0, 8.5, 400, SHELL, -1, -3)],
    # ITEMPREVIEW_INTERNAL 45918: GUISetFont(11, 200, Default, "Arial") 45919;
    # GUICtrlSetDefColor(16777215) 45925; GUICtrlSetDefColor(0) 45932.
    "F10": [
        (0, 11.0, 200, "Arial", -1, -3),
        (2, 11.0, 200, "Arial", 16777215, -3),
        (4, 11.0, 200, "Arial", 0, -3),
    ],
    # SHOWWAITSPLASH 52890: GUICtrlSetDefBkColor(9462817) 52892,
    # GUICtrlSetDefColor(16777215) 52893.
    "F12": [(0, 8.5, 400, SHELL, 16777215, 9462817)],
    # SHOWWAITSPLASH2 52914: same defaults 52916/52917.
    "F13": [(0, 8.5, 400, SHELL, 16777215, 9462817)],
    # CREATEMOD 53103: GUISetFont(10, $FW_NORMAL, 0, $G_LVFONT) 53112,
    # GUICtrlSetDefBkColor($C_BACKCOLOR) 53114.
    "F14": [
        (0, 8.5, 400, SHELL, -1, -3),
        (10, 10.0, 400, BOOKMAN, -1, 14340007),
    ],
    # GET2VAL 54411: GUISetFont(10, $FW_NORMAL, 0, $G_LVFONT) 54417.
    "F15": [
        (0, 8.5, 400, SHELL, -1, -3),
        (9, 10.0, 400, BOOKMAN, -1, -3),
    ],
    # INILOAD 55263: GUICtrlSetDefBkColor($COL_BACKCOLOR) 55272,
    # GUISetFont(12, $FW_NORMAL, 0, "MS Shell Dlg") 55273.
    "F16": [
        (0, 8.5, 400, SHELL, -1, -3),
        (12, 12.0, 400, SHELL, -1, 14340007),
    ],
    # SHOWINFOMSG 55457: fonts/colours are explicit per control.
    "F17": [(0, 8.5, 400, SHELL, -1, -3)],
    # YESNO 55550: fonts/colours are explicit per control.
    "F18": [(0, 8.5, 400, SHELL, -1, -3)],
    # GETOBJECTPERCENT 55656: CREATEFRAME, then GUISetFont(10, ..., $G_LVFONT) 55659.
    "F19": [
        (0, 8.5, 400, SHELL, -1, -3),
        (4, 10.0, 400, BOOKMAN, -1, -3),
    ],
    # GETOBJECTREPLACE 55724: GUISetFont(10, ...) 55727 after CREATEFRAME.
    "F20": [
        (0, 8.5, 400, SHELL, -1, -3),
        (4, 10.0, 400, BOOKMAN, -1, -3),
    ],
    # GETUSERVALUES 55796: GUISetFont(10, ...) 55798 after CREATEFRAME.
    "F21": [
        (0, 8.5, 400, SHELL, -1, -3),
        (4, 10.0, 400, BOOKMAN, -1, -3),
    ],
    # STRING_TO_BINARY 55856: GUISetFont(10, ...) 55858 after CREATEFRAME.
    "F22": [
        (0, 8.5, 400, SHELL, -1, -3),
        (4, 10.0, 400, BOOKMAN, -1, -3),
    ],
    # GETUSERGUID 55905: GUISetFont(10, $FW_NORMAL, 0, $G_LVFONT) 55906
    # before any control; GUISetBkColor(14737568) 55912 sets the window only.
    "F23": [(0, 10.0, 400, BOOKMAN, -1, -3)],
    # CLONEFARMFIELD 57956: CREATEFRAME.
    "F25": [(0, 8.5, 400, SHELL, -1, -3)],
    # GUILAYERED 58237: CREATEWINDOW.
    "F26": [(0, 8.5, 400, SHELL, -1, -3)],
    # CREATEIGNOREGUI 58376: CREATEFRAME.
    "F27": [(0, 8.5, 400, SHELL, -1, -3)],
    # CREATEHISTORYGUI 58646: CREATEFRAME.
    "F28": [(0, 8.5, 400, SHELL, -1, -3)],
    # CREATEFERTILITYGUI 58714: GUISetFont(8, 400, 0, $G_LVFONT) 58722,
    # GUISetBkColor(14340007) 58723.
    "F29": [
        (0, 8.5, 400, SHELL, -1, -3),
        (10, 8.0, 400, BOOKMAN, -1, -3),
    ],
    # SHOWITEMINFO 60644: GUISetFont(10, 400, 0, $G_LVFONT) 60645, CREATEWINDOW.
    "F30": [(0, 10.0, 400, BOOKMAN, -1, -3)],
    # CREATEMENUGUI 62714: GUISetFont(10, $FW_NORMAL, 0, $G_LVFONT) 62722;
    # GUICtrlSetDefBkColor(14340007) 62766 (before CREATEDEFBUTTONS at 62767).
    "F35": [
        (0, 8.5, 400, SHELL, -1, -3),
        (6, 10.0, 400, BOOKMAN, -1, -3),
        (59, 10.0, 400, BOOKMAN, -1, 14340007),
    ],
    # _PROGRESSON 63167: GUISetBkColor($C_BACKCOLOR) 63168,
    # GUICtrlSetDefBkColor(14340007) 63169, GUICtrlSetDefColor(16777215) 63170.
    "F38": [(0, 8.5, 400, SHELL, 16777215, 14340007)],
    # _PROGRESSONSTART 63194: same defaults 63195-63197.
    "F39": [(0, 8.5, 400, SHELL, 16777215, 14340007)],
    # CREATEJOINGUI 63752: GUISetBkColor(14340007) 63804,
    # GUICtrlSetDefBkColor(14340007) 63805, GUISetFont(10, ...) 63806.
    "F40": [
        (0, 8.5, 400, SHELL, -1, -3),
        (23, 10.0, 400, BOOKMAN, -1, 14340007),
    ],
    # CREATEEMERGENCYGUI 64331: colours 64356/64357, GUISetFont(10, ...) 64358.
    "F41": [
        (0, 8.5, 400, SHELL, -1, -3),
        (15, 10.0, 400, BOOKMAN, -1, 14340007),
    ],
    # CREATEMODMANGUI 64460: colours 64514/64515, GUISetFont(10, ...) 64516.
    "F42": [
        (0, 8.5, 400, SHELL, -1, -3),
        (23, 10.0, 400, BOOKMAN, -1, 14340007),
    ],
    # CREATEGLOBALGUI 65057: GUISetFont(11, $FW_NORMAL, 0, $G_LVFONT) 65065.
    "F43": [
        (0, 8.5, 400, SHELL, -1, -3),
        (10, 11.0, 400, BOOKMAN, -1, -3),
    ],
    # CREATEABOUTGUI 65482: GUISetBkColor 65488, DefBkColor 65489,
    # GUISetFont(11, ...) 65490.
    "F44": [
        (0, 8.5, 400, SHELL, -1, -3),
        (10, 11.0, 400, BOOKMAN, -1, 14340007),
    ],
    # DISPLAYWINDOW 65937: GUISetFont(10, 400, 0, $G_LVFONT) 65960,
    # GUICtrlSetDefBkColor 65963; CREATEDEFBUTTONS called at 65961.
    "F45": [
        (0, 8.5, 400, SHELL, -1, -3),
        (20, 10.0, 400, BOOKMAN, -1, -3),
    ],
    # MODCOLLECTGUIDS 67092: CREATEFRAME; nested _PROGRESSON owns its defaults.
    "F46": [(0, 8.5, 400, SHELL, -1, -3)],
    # CREATEGUIDMGR 67859: colours 67868/67869, GUISetFont(9, ...) 67870.
    "F47": [
        (0, 8.5, 400, SHELL, -1, -3),
        (11, 9.0, 400, BOOKMAN, -1, 14340007),
    ],
    # CREATEEFFECTLISTGUI 68128: colours 68156/68157, GUISetFont(9, ...) 68158.
    "F48": [
        (0, 8.5, 400, SHELL, -1, -3),
        (17, 9.0, 400, BOOKMAN, -1, 14340007),
    ],
    # INITHTML 68355: GUICtrlSetDefBkColor($COL_BACKCOLOR) 68362, no GUISetFont.
    "F49": [
        (0, 8.5, 400, SHELL, -1, -3),
        (9, 8.5, 400, SHELL, -1, 14340007),
    ],
    # CREATESPLITASSETSGUI 68583: CREATEWINDOW.
    "F50": [(0, 8.5, 400, SHELL, -1, -3)],
    # CREATEDOCKLANDSGUI 68916: GUISetFont(10, 400, 0, $G_LVFONT) 68917,
    # GUICtrlSetDefBkColor 68978.
    "F51": [
        (0, 10.0, 400, BOOKMAN, -1, -3),
        (104, 10.0, 400, BOOKMAN, -1, 14340007),
    ],
    # CREATERESEARCHGUI 69998: GUISetFont(10, ...) 70007, DefBkColor 70051.
    "F52": [
        (0, 8.5, 400, SHELL, -1, -3),
        (10, 10.0, 400, BOOKMAN, -1, -3),
        (72, 10.0, 400, BOOKMAN, -1, 14340007),
    ],
    # FILTERXML 70832: GUISetFont(10, 200, 0, $G_LVFONT) 70838 after
    # CREATEWINDOW (67713-67720) and the header label 70834 -> weight 200.
    "F54": [
        (0, 8.5, 400, SHELL, -1, -3),
        (9, 10.0, 200, BOOKMAN, -1, -3),
    ],
    # GLOBALFINDER 71297: GUISetFont(10, 400, 0, $G_LVFONT) 71299 after CREATEFRAME.
    "F55": [
        (0, 8.5, 400, SHELL, -1, -3),
        (4, 10.0, 400, BOOKMAN, -1, -3),
    ],
    # GUITRANSLATOR 74612: CREATEWINDOW.
    "F56": [(0, 8.5, 400, SHELL, -1, -3)],
    # CREATEDEMANDPREVIEW 75019: GUISetFont(10, 400, 0, $G_LVFONT) 75020.
    "F57": [(0, 10.0, 400, BOOKMAN, -1, -3)],
    # CREATENEWMENU 75671: GUISetFont(10, $FW_NORMAL, Default, $G_LVFONT) 75672.
    # (seq 90-91 after NEWMENUUPDATE keep the primary window state, not the
    # stale $PARENT simulator artifact.)
    "F58": [(0, 10.0, 400, BOOKMAN, -1, -3)],
    # CREATENEWPRODCHAIN 76116: GUISetFont(10, 400, 0, $G_LVFONT) 76117.
    "F59": [(0, 10.0, 400, BOOKMAN, -1, -3)],
    # WORLDMAPPER 76877: GUISetFont(11, $FW_NORMAL, 0, $G_LVFONT) 76878.
    # (seq 75-76 created in the event handler keep the primary window state.)
    "F60": [(7, 11.0, 400, BOOKMAN, -1, -3)],
    # CROPSESSIONSHOT 77910: CREATEFRAME.
    "F61": [(0, 8.5, 400, SHELL, -1, -3)],
    # GETSESSIONNAME 78019: GUISetFont(11, $FW_NORMAL, 0, $G_LVFONT) 78022.
    "F62": [
        (0, 8.5, 400, SHELL, -1, -3),
        (4, 11.0, 400, BOOKMAN, -1, -3),
    ],
    # CREATEBUILDMENUGUI 78260: GUISetFont(11, $FW_NORMAL, 0, $G_LVFONT) 78268.
    "F63": [
        (0, 8.5, 400, SHELL, -1, -3),
        (10, 11.0, 400, BOOKMAN, -1, -3),
    ],
}

FUNC_RE = re.compile(r"^\s*Func\s+([A-Za-z_][A-Za-z0-9_]*)\s*\(", re.I)
ENDFUNC_RE = re.compile(r"^\s*EndFunc\b", re.I)
WHILE1_RE = re.compile(r"^\s*While\s+(1|True|-1)\s*$", re.I)


def load_message_loop_lines() -> dict[str, int]:
    """First `While 1` line of every AutoIt function (message loop marker)."""
    lines: dict[str, int] = {}
    current = None
    for number, text in enumerate(
        AUTOIT_SRC.read_text(encoding="utf-8", errors="replace").splitlines(), start=1
    ):
        m = FUNC_RE.match(text)
        if m:
            current = m.group(1).upper()
            continue
        if ENDFUNC_RE.match(text):
            current = None
            continue
        if current and current not in lines and WHILE1_RE.match(text):
            lines[current] = number
    return lines


def is_prefix(a: list, b: list) -> bool:
    return len(a) <= len(b) and list(b[: len(a)]) == list(a)


def is_while1(loop: dict) -> bool:
    return loop.get("kind") == "While" and str(loop.get("formula", "")).strip().lower() in (
        "while 1",
        "while true",
        "while -1",
    )


def creation_props(inst: dict, while_lines: dict[str, int]) -> list[dict]:
    """Creation-time props of a raw instance (see module docstring)."""
    ic = inst.get("condition") or []
    fn_inst = (inst.get("function") or "").upper()
    call_chain = [c.upper() for c in (inst.get("call_chain") or [])]
    runtime_created = any(is_while1(loop) for loop in inst.get("loop") or [])
    out: list[dict] = []
    for prop in inst.get("props") or []:
        pc = prop.get("condition") or []
        fn = (prop.get("function") or "").upper()
        if runtime_created:
            # Controls created inside a message loop (F60 seq 75/76): the
            # creation props are the same-function calls from the creation
            # line on; later event-loop props have extra event conditions.
            if fn == fn_inst and prop["line"] >= inst["source_line"]:
                out.append(prop)
            continue
        if fn == fn_inst:
            wl = while_lines.get(fn)
            if wl is not None and prop["line"] >= wl:
                continue
        if not pc or is_prefix(pc, ic):
            out.append(prop)
            continue
        if fn in call_chain:
            wl = while_lines.get(fn)
            if wl is None or prop["line"] < wl:
                out.append(prop)
                continue
        if fn == fn_inst:
            wl = while_lines.get(fn)
            if wl is not None and prop["line"] < wl:
                out.append(prop)
    return out


def base_state(fid: str, seq: int) -> tuple[float, int, str, int, int]:
    runs = BASE_STATE_RUNS[fid]
    chosen = runs[0]
    for run in runs:
        if seq >= run[0]:
            chosen = run
    _, pt, weight, face, def_fg, def_bg = chosen
    return float(pt), int(weight), face, int(def_fg), int(def_bg)


def image_summary(image: dict | None) -> dict | None:
    """Normalize a raw image dict like extract_ui_forms._image_summary."""
    if not isinstance(image, dict):
        return None
    out = {
        "file": image.get("file") or image.get("rel") or None,
        "exists": image.get("exists"),
        "dynamic": bool(image.get("dynamic")),
        "status": image.get("status"),
        "expr": image.get("expr"),
    }
    for key in ("width", "height", "candidates", "path"):
        if image.get(key) is not None:
            out[key] = image[key]
    return out


def dedupe_images(images: list[dict]) -> list[dict]:
    seen = set()
    out = []
    for image in images:
        key = json.dumps(image, sort_keys=True, ensure_ascii=False)
        if key not in seen:
            seen.add(key)
            out.append(image)
    return out


def png_args_image(resolved: dict, args_expr: list) -> dict | None:
    """`_GUICtrlSetPng` resolved args -> image summary when a res path exists."""
    args = resolved.get("args") or []
    chosen = None
    for arg in args:
        if isinstance(arg, str) and arg.replace("/", "\\").lower().endswith(
            (".bmp", ".png", ".jpg", ".gif")
        ):
            chosen = arg
    if chosen is None:
        return None
    file_name = chosen.replace("\\", "/").rsplit("/", 1)[-1]
    expr = args_expr[-1] if args_expr else chosen
    return {
        "file": file_name,
        "rel": file_name,
        "exists": True,
        "dynamic": False,
        "status": "resolved",
        "expr": expr,
        "path": chosen,
    }


def final_image(inst: dict, props: list[dict]) -> tuple[str, list[str], bool]:
    images: list[dict] = []
    for image in inst.get("images") or []:
        summary = image_summary(image)
        if summary:
            images.append(summary)
    last: str | None = None
    dynamic = any(image.get("dynamic") for image in images)
    for prop in props:
        kind = prop["kind"].upper()
        resolved = prop.get("resolved") or {}
        if kind == "GUICTRLSETIMAGE":
            summary = image_summary(resolved.get("image"))
            if summary:
                images.append(summary)
                if summary.get("dynamic"):
                    dynamic = True
                if summary.get("file"):
                    last = summary["file"]
        elif kind == "GUICTRLSETPNG":
            raw_image = resolved.get("image") or resolved.get("front")
            summary = image_summary(raw_image) if isinstance(raw_image, dict) else None
            if summary is None:
                summary = png_args_image(resolved, prop.get("args_expr") or [])
            if summary:
                images.append(summary)
                if summary.get("dynamic"):
                    dynamic = True
                if summary.get("file"):
                    last = summary["file"]
    images = dedupe_images(images)
    files = list(dict.fromkeys(image.get("file") for image in images if image.get("file")))
    if inst.get("var") == "$BTSWITCHLANG":
        return "", files, True
    if last:
        return last, files, dynamic
    if files:
        return files[0], files, dynamic
    return "", files, dynamic


def final_tooltip(props: list[dict]) -> tuple[str, str, str]:
    last = None
    for prop in props:
        if prop["kind"] == "GUICtrlSetTip":
            last = prop
    if last is None:
        return "", "", ""
    resolved = last.get("resolved") or {}
    de = resolved.get("text") if isinstance(resolved.get("text"), str) else ""
    key = resolved.get("text_key") if isinstance(resolved.get("text_key"), str) else ""
    args = last.get("args_expr") or []
    expr = args[-1] if args else None
    en = parse_autoit_expr_en(expr, "") if isinstance(expr, str) else ""
    if not en and key:
        en = key
    if not en:
        en = de
    return en, de, key


def final_font(props: list[dict], base: tuple) -> tuple[float, int, str]:
    pt, weight, face, _def_fg, _def_bg = base
    last = None
    for prop in props:
        if prop["kind"] == "GUICtrlSetFont":
            last = prop.get("resolved") or {}
    if last:
        size = last.get("size")
        if isinstance(size, (int, float)) and not isinstance(size, bool):
            pt = float(size)
        w = last.get("weight")
        if isinstance(w, (int, float)) and not isinstance(w, bool):
            weight = int(w)
        font_face = last.get("font")
        if isinstance(font_face, str) and font_face:
            face = font_face
    return pt, weight, face


def final_colors(props: list[dict], kind: str, base: tuple) -> tuple[int, int]:
    _pt, _weight, _face, def_fg, def_bg = base
    fg = def_fg
    bg = -3
    if def_bg != -3 and kind in DEF_BKCOLOR_KINDS:
        bg = def_bg
    for prop in props:
        color = (prop.get("resolved") or {}).get("color") or {}
        value = color.get("value")
        if not isinstance(value, int) or isinstance(value, bool):
            continue
        if prop["kind"] == "GUICtrlSetColor":
            fg = value
        elif prop["kind"] == "GUICtrlSetBkColor":
            bg = value
    return fg, bg


def state_of(props: list[dict]) -> tuple[bool, bool, bool]:
    visible, enabled, checked = True, True, False
    for prop in props:
        if prop["kind"] != "GUICtrlSetState":
            continue
        names = ((prop.get("resolved") or {}).get("state") or {}).get("names") or []
        if "$GUI_HIDE" in names:
            visible = False
        elif "$GUI_SHOW" in names:
            visible = True
        if "$GUI_DISABLE" in names:
            enabled = False
        elif "$GUI_ENABLE" in names:
            enabled = True
        if "$GUI_CHECKED" in names:
            checked = True
        elif "$GUI_UNCHECKED" in names:
            checked = False
    return visible, enabled, checked


def text_key_of(text: dict) -> str:
    """Translation key or "" (F60's `$CONNECTS` ListView has two keys: join)."""
    key = text.get("key")
    if isinstance(key, str):
        return key
    if isinstance(key, list):
        return "|".join(item for item in key if isinstance(item, str))
    return ""


def condition_of(inst: dict) -> str:
    joined = " ".join(inst.get("condition") or [])
    if "IsArray($ATABPOS)" in joined:
        return "TabBkColor"
    if "$G_MANUAL_GUID" in joined:
        return "ManualGuidButton" if "Not(" in joined else "ManualGuidInput"
    return "None"


class ExtraForm:
    def __init__(self, fid: str, raw: dict, inv: dict, reverse_de: dict, while_lines: dict):
        self.id = fid
        self.raw = raw
        self.inv = inv
        self.translations_reverse_de = reverse_de
        self.while_lines = while_lines
        self.function = raw["function"]
        self.kind = inv["kind"]
        self.variable = inv["variable"]
        assert self.variable == inv["variable"]

        # --- primary window record and secondary form_creates -------------
        records = raw.get("form_creates") or []
        primary_indices = [i for i, rec in enumerate(records) if rec.get("var") == self.variable]
        assert len(primary_indices) == 1, (fid, len(primary_indices))
        self.primary_index = primary_indices[0]
        self.primary_record = records[self.primary_index]

        # --- merge primary-window instances in creation order -------------
        own = list(raw.get("own") or [])
        extras = list(raw.get("extra_instances") or [])
        merged = list(own)
        for extra in extras:
            assert extra.get("window") == self.variable, (fid, extra.get("seq"))
            insert_at = len(merged)
            for i, inst in enumerate(merged):
                if inst["source_line"] > extra["source_line"]:
                    insert_at = i
                    break
            merged.insert(insert_at, extra)
        self.instances = merged
        for ordinal, inst in enumerate(self.instances, start=1):
            inst["_synthetic_id"] = f"{fid}-I{ordinal:04d}"
        self.inventory_total = len(self.instances)

        self.skipped: list[dict] = []
        self.menus: list[dict] = []
        self.controls: list[dict] = []
        self._build()

    def text(self, inst: dict, kind: str) -> tuple[str, str]:
        text = inst.get("text") or {}
        if kind == "Pic":
            return "", ""
        expr = text.get("expr")
        final = text.get("final") or ""
        status = text.get("status")
        if status in ("empty", "none"):
            return "", ""
        en = parse_autoit_expr_en(expr, "")
        de = final
        if status == "literal":
            if en:
                de = en
            elif final:
                en = final
            return en, de
        if not en:
            en = self.translations_reverse_de.get(final, "") or text.get("key") or ""
        if not en:
            en = final
        return en, de

    def _build(self) -> None:
        current_menu = None
        last_var = ""
        for inst in self.instances:
            kind = inst["kind"]
            if kind == "ContextMenu":
                parent = inst.get("parent") or {}
                owner = parent.get("var") or parent.get("expr") or ""
                if not owner:
                    # GUICtrlCreateContextMenu() with no argument attaches to
                    # the last control created in the active GUI (AutoIt docs).
                    owner = last_var or "$GUI"
                current_menu = {
                    "var": inst.get("var") or "",
                    "owner": owner,
                    "items": [],
                    "line": inst["source_line"],
                }
                self.menus.append(current_menu)
                continue
            if kind == "MenuItem":
                if current_menu is None:
                    continue
                text = inst.get("text") or {}
                expr = text.get("expr")
                en = parse_autoit_expr_en(expr, "")
                de = text.get("final") or ""
                if not expr or str(expr).strip() == '""':
                    en, de = "", ""
                elif not en:
                    en = (
                        self.translations_reverse_de.get(de, "")
                        or text.get("key")
                        or text.get("final")
                        or ""
                    )
                disabled = False
                for prop in creation_props(inst, self.while_lines):
                    if prop["kind"] != "GUICtrlSetState":
                        continue
                    names = ((prop.get("resolved") or {}).get("state") or {}).get("names") or []
                    if "$GUI_DISABLE" in names:
                        disabled = True
                    elif "$GUI_ENABLE" in names:
                        disabled = False
                current_menu["items"].append(
                    {
                        "var": inst.get("var") or "",
                        "en": en,
                        "de": de,
                        "line": inst["source_line"],
                        "separator": en == "",
                        "disabled": disabled and en != "",
                    }
                )
                continue
            if kind in SKIP_REASONS:
                self.skipped.append(
                    {
                        "instance": inst["_synthetic_id"],
                        "kind": kind,
                        "reason": SKIP_REASONS[kind],
                    }
                )
                if inst.get("var"):
                    last_var = inst["var"]
                continue
            assert kind in NATIVE_KINDS, (self.id, inst["seq"], kind)
            props = creation_props(inst, self.while_lines)
            seq = inst["seq"]
            base = base_state(self.id, seq)
            text_en, text_de = self.text(inst, kind)
            geometry = inst.get("geometry") or {}

            def geom(axis: str) -> int:
                value = (geometry.get(axis) or {}).get("value")
                if isinstance(value, (int, float)) and not isinstance(value, bool):
                    return int(value)
                return 0

            style = inst.get("style") or {}
            style_value = style.get("value")
            style_value = (
                int(style_value)
                if isinstance(style_value, (int, float)) and not isinstance(style_value, bool)
                else -1
            )
            exstyle = inst.get("exstyle") or {}
            exstyle_value = exstyle.get("value")
            exstyle_value = (
                int(exstyle_value)
                if isinstance(exstyle_value, (int, float)) and not isinstance(exstyle_value, bool)
                else -1
            )
            image, images, dynamic_image = final_image(inst, props)
            tip_en, tip_de, tip_key = final_tooltip(props)
            pt, weight, face = final_font(props, base)
            fg, bg = final_colors(props, kind, base)
            visible, enabled, checked = state_of(props)
            self.controls.append(
                {
                    "instance": inst["_synthetic_id"],
                    "line": inst["source_line"],
                    "function": inst["function"],
                    "kind": kind,
                    "var": inst.get("var") or "",
                    "text_key": text_key_of(inst.get("text") or {}),
                    "text_en": text_en,
                    "text_de": text_de,
                    "rect": (
                        geom("x"),
                        geom("y"),
                        geom("w"),
                        geom("h"),
                    ),
                    "style_value": style_value,
                    "style_expr": style.get("expr") or "",
                    "exstyle_value": exstyle_value,
                    "exstyle_expr": exstyle.get("expr") or "",
                    "parent": (inst.get("parent") or {}).get("var") or "",
                    "image": image,
                    "images": images,
                    "dynamic_image": dynamic_image,
                    "tooltip_key": tip_key,
                    "tooltip_en": tip_en,
                    "tooltip_de": tip_de,
                    "font": (pt, weight, face),
                    "fg": fg,
                    "bg": bg,
                    "visible": visible,
                    "enabled": enabled,
                    "checked": checked,
                    "condition": condition_of(inst),
                }
            )
            if inst.get("var"):
                last_var = inst["var"]

    def window_fields(self, record: dict, *, primary: bool) -> dict:
        title = (record.get("title") or {}).get("value") or ""
        width = (record.get("width") or {}).get("value")
        height = (record.get("height") or {}).get("value")
        style = (record.get("style") or {}).get("value")
        exstyle = (record.get("exstyle") or {}).get("value")
        width = int(width) if isinstance(width, (int, float)) and not isinstance(width, bool) else 0
        height = int(height) if isinstance(height, (int, float)) and not isinstance(height, bool) else 0
        style_u32 = (int(style) if isinstance(style, (int, float)) and not isinstance(style, bool) else 0) & 0xFFFFFFFF
        # exStyle -1 (F23 `+ -1`) / unresolved "Default" (F07-F09) -> 0.
        if isinstance(exstyle, (int, float)) and not isinstance(exstyle, bool) and exstyle >= 0:
            exstyle_u32 = int(exstyle) & 0xFFFFFFFF
        else:
            exstyle_u32 = 0
        color_key = 0x00FF00FF if (exstyle_u32 & 0x80000) else 0
        background = BACKGROUND_OVERRIDES.get(self.id, BACKCOLOR) if primary else BACKCOLOR
        return {
            "title": title,
            "width": width,
            "height": height,
            "style": style_u32,
            "exstyle": exstyle_u32,
            "color_key": color_key,
            "background": background,
            "function": record.get("function") or "",
            "source_line": record.get("line") or 0,
        }


# ---------------------------------------------------------------------------
# Emission
# ---------------------------------------------------------------------------


def emit_window_spec(lines: list[str], const_name: str, fields: dict, comment: str = "") -> None:
    lines.append("#[rustfmt::skip]")
    lines.append(f"pub const {const_name}: WindowSpec = WindowSpec {{")
    lines.append(f"    title: {rust_str(fields['title'])},")
    lines.append(f"    width: {fields['width']},")
    lines.append(f"    height: {fields['height']},")
    if comment:
        lines.append(f"    style: 0x{fields['style']:08X}, // {comment}")
    else:
        lines.append(f"    style: 0x{fields['style']:08X},")
    lines.append(f"    exstyle: 0x{fields['exstyle']:08X},")
    lines.append(f"    color_key: 0x{fields['color_key']:08X},")
    lines.append(f"    background: 0x{fields['background']:08X},")
    lines.append(f"    function: {rust_str(fields['function'])},")
    lines.append(f"    source_line: {fields['source_line']},")
    lines.append("};")
    lines.append("")


def control_row(row: dict) -> str:
    x, y, w, h = row["rect"]
    pt, weight, face = row["font"]
    return (
        "    ControlSpec { instance: %s, line: %d, function: %s, kind: Kind::%s, var: %s, "
        "text_key: %s, text_en: %s, text_de: %s, rect: Rect { x: %d, y: %d, w: %d, h: %d }, "
        "style_value: %d, style_expr: %s, exstyle_value: %d, exstyle_expr: %s, parent: %s, "
        "image: %s, images: &[%s], dynamic_image: %s, tooltip_key: %s, tooltip_en: %s, tooltip_de: %s, "
        "font: FontSpec { pt: %s, weight: %d, face: %s }, fg: %d, bg: %d, "
        "visible: %s, enabled: %s, checked: %s, condition: Condition::%s, "
        "init_kinds: &[], init_lines: &[] },"
        % (
            rust_str(row["instance"]),
            row["line"],
            rust_str(row["function"]),
            row["kind"],
            rust_str(row["var"]),
            rust_str(row["text_key"]),
            rust_str(row["text_en"]),
            rust_str(row["text_de"]),
            x,
            y,
            w,
            h,
            row["style_value"],
            rust_str(row["style_expr"]),
            row["exstyle_value"],
            rust_str(row["exstyle_expr"]),
            rust_str(row["parent"]),
            rust_str(row["image"]),
            ", ".join(rust_str(f) for f in row["images"]),
            "true" if row["dynamic_image"] else "false",
            rust_str(row["tooltip_key"]),
            rust_str(row["tooltip_en"]),
            rust_str(row["tooltip_de"]),
            repr(pt),
            weight,
            rust_str(face),
            row["fg"],
            row["bg"],
            "true" if row["visible"] else "false",
            "true" if row["enabled"] else "false",
            "true" if row["checked"] else "false",
            row["condition"],
        )
    )


def emit_menus(lines: list[str], const_name: str, menus: list[dict]) -> None:
    lines.append("#[rustfmt::skip]")
    lines.append(f"pub const {const_name}: &[MenuSpec] = &[")
    for menu in menus:
        items = ", ".join(
            "MenuItemSpec { var: %s, text_en: %s, text_de: %s, line: %d, separator: %s, disabled: %s }"
            % (
                rust_str(item["var"]),
                rust_str(item["en"]),
                rust_str(item["de"]),
                item["line"],
                "true" if item["separator"] else "false",
                "true" if item["disabled"] else "false",
            )
            for item in menu["items"]
        )
        lines.append(
            "    MenuSpec { var: %s, owner: %s, line: %d, items: &[%s] },"
            % (rust_str(menu["var"]), rust_str(menu["owner"]), menu["line"], items)
        )
    lines.append("];")
    lines.append("")


def generate(forms: list[ExtraForm]) -> str:
    lines: list[str] = []
    lines.append(
        "// @generated by tools/gen_form_data_extra.py from target/tmp/gui-specs/expansions_raw.json"
    )
    lines.append(
        "// (expanded from _research/ui-forms/forms.json; source: _research/autoit/AssetEditor.decoded.au3,"
    )
    lines.append("// hash 0D2723C6...EF22F716).")
    lines.append("// Do not edit by hand; rerun `python crates/modtool-gui/tools/gen_form_data_extra.py`.")
    lines.append("//")
    lines.append(
        "// 50 remaining AutoIt forms (F05..F63 without F11/F24/F31-F34/F36/F37/F53). Entries are in"
    )
    lines.append(
        "// AutoIt creation order (z-order / tab order). German text is the original trans_ger.xml"
    )
    lines.append(
        "// translation; English is the AutoIt source key (or recovered through the translation table for"
    )
    lines.append("// dynamic captions). `text_key` is \"\" when the inventory has no translation key.")
    lines.append("//")
    lines.append("// Synthetic instance ids: expansions_raw.json has no inventory instance_id and its seq")
    lines.append(
        "// numbers have gaps (F60 starts at 7) and collide for F54's two extra native ComboBoxEx rows"
    )
    lines.append(
        "// (seq 26/27). Ids `F{id}-I{n:04d}` are therefore assigned 1-based in creation order over the"
    )
    lines.append(
        "// merged primary-window instance list (controls + menu rows + skipped rows); the two F54"
    )
    lines.append("// ComboBoxEx rows are inserted by source line (70887/70890) between `$DB` and `$IVALUE`.")
    lines.append("//")
    lines.append(
        "// `inventory_total` is the number of expanded instance rows of the form in expansions_raw.json"
    )
    lines.append(
        "// (own + extra_instances; forms.json carries no expanded total, only static call-site counts)."
    )
    lines.append(
        "// It reconciles exactly: controls.len() + skipped.len() + menu rows == inventory_total."
    )
    lines.append("//")
    lines.append(
        "// Window: primary form_creates record whose var == inventory variable. Unresolved width/height"
    )
    lines.append(
        "// and exStyle -1/Default are stored as 0. color_key = 0x00FF00FF iff exStyle has WS_EX_LAYERED,"
    )
    lines.append(
        "// else 0. background = 0x00DACFA7 except F23 (GUISetBkColor(14737568) = 0x00E0E0A0, 55912)."
    )
    lines.append(
        "// secondary_windows lists the distinct other GUICreate calls seen while expanding the form"
    )
    lines.append(
        "// (helper dialogs such as $INFODLG/$PROGRESSGUI/$MODMANGUI), deduplicated by var/function/line."
    )
    lines.append("//")
    lines.append(
        "// Base fonts/default colours come from the source GUISetFont / GUICtrlSetDefColor /"
    )
    lines.append(
        "// GUICtrlSetDefBkColor call order (BASE_STATE_RUNS in the generator), keyed by raw creation"
    )
    lines.append(
        "// seq; def_bg is applied only to Button/Input/Edit/Combo/ListView (base generator rule)."
    )
    lines.append(
        "// Only creation-time props are applied: runtime event-handler props in expansions_raw.json"
    )
    lines.append(
        "// (recorded because the simulator executes each While 1 body once) are filtered out."
    )
    lines.append(
        "// ListViewItem, GIF and Obj rows are listed in `skipped` with the reason to implement;"
    )
    lines.append(
        "// Group rows (GUICtrlCreateGroup) are emitted as native Kind::Group controls (BS_GROUPBOX)."
    )
    lines.append("")
    lines.append(
        "use crate::form::{Condition, ControlSpec, FontSpec, Kind, MenuItemSpec, MenuSpec, Rect, WindowSpec};"
    )
    lines.append("")
    lines.append("/// Native form specification for one of the remaining 50 AutoIt forms.")
    lines.append("#[derive(Debug, Clone, Copy)]")
    lines.append("pub struct ExtraFormSpec {")
    lines.append("    /// Inventory form id (`F05`..`F63`).")
    lines.append("    pub id: &'static str,")
    lines.append("    /// Entry-point AutoIt function (`TITLESPLASH`, ...).")
    lines.append("    pub function: &'static str,")
    lines.append("    /// Inventory kind label (`dialog`, `dialog_tool`, `editor_extra`, ...).")
    lines.append("    pub kind: &'static str,")
    lines.append("    pub window: WindowSpec,")
    lines.append("    pub controls: &'static [ControlSpec],")
    lines.append("    pub menus: &'static [MenuSpec],")
    lines.append("    /// Expanded instance rows in expansions_raw.json (controls + skipped + menu rows).")
    lines.append("    pub inventory_total: usize,")
    lines.append("    /// Raw instances not emitted as native ControlSpec (ListViewItem/GIF/Obj).")
    lines.append("    pub skipped: &'static [SkippedInstance],")
    lines.append("    /// Distinct other GUICreate records seen while expanding the form.")
    lines.append("    pub secondary_windows: &'static [WindowSpec],")
    lines.append("}")
    lines.append("")
    lines.append("/// A raw instance row that is intentionally not emitted as a native control.")
    lines.append("#[derive(Debug, Clone, Copy, PartialEq, Eq)]")
    lines.append("pub struct SkippedInstance {")
    lines.append("    pub instance: &'static str,")
    lines.append("    pub kind: &'static str,")
    lines.append("    pub reason: &'static str,")
    lines.append("}")
    lines.append("")

    for form in forms:
        p = f"EXTRA_{form.id}"
        secondary = [r for i, r in enumerate(form.raw.get("form_creates") or []) if i != form.primary_index]
        # Deduplicate secondary records with the same key (distinct helper windows).
        seen = set()
        distinct_secondary = []
        for rec in secondary:
            key = (rec.get("var"), rec.get("function"), rec.get("line"))
            if key in seen:
                continue
            seen.add(key)
            distinct_secondary.append(rec)

        win = form.window_fields(form.primary_record, primary=True)
        emit_window_spec(
            lines,
            f"{p}_WINDOW",
            win,
            comment=f"{form.function} (primary window {form.variable})",
        )

        lines.append("#[rustfmt::skip]")
        lines.append(f"pub const {p}_CONTROLS: &[ControlSpec] = &[")
        for row in form.controls:
            lines.append(control_row(row))
        lines.append("];")
        lines.append("")

        emit_menus(lines, f"{p}_MENUS", form.menus)

        lines.append("#[rustfmt::skip]")
        lines.append(f"pub const {p}_SKIPPED: &[SkippedInstance] = &[")
        for skip in form.skipped:
            lines.append(
                "    SkippedInstance { instance: %s, kind: %s, reason: %s },"
                % (rust_str(skip["instance"]), rust_str(skip["kind"]), rust_str(skip["reason"]))
            )
        lines.append("];")
        lines.append("")

        lines.append("#[rustfmt::skip]")
        lines.append(f"pub const {p}_SECONDARY_WINDOWS: &[WindowSpec] = &[")
        for rec in distinct_secondary:
            sec = form.window_fields(rec, primary=False)
            lines.append(
                "    WindowSpec { title: %s, width: %d, height: %d, style: 0x%08X, exstyle: 0x%08X, "
                "color_key: 0x%08X, background: 0x%08X, function: %s, source_line: %d },"
                % (
                    rust_str(sec["title"]),
                    sec["width"],
                    sec["height"],
                    sec["style"],
                    sec["exstyle"],
                    sec["color_key"],
                    sec["background"],
                    rust_str(sec["function"]),
                    sec["source_line"],
                )
            )
        lines.append("];")
        lines.append("")

    lines.append("/// All 50 remaining AutoIt forms in inventory order (F05..F63).")
    lines.append("pub const EXTRA_FORMS: &[ExtraFormSpec] = &[")
    for form in forms:
        p = f"EXTRA_{form.id}"
        lines.append("    ExtraFormSpec {")
        lines.append(f"        id: {rust_str(form.id)},")
        lines.append(f"        function: {rust_str(form.function)},")
        lines.append(f"        kind: {rust_str(form.kind)},")
        lines.append(f"        window: {p}_WINDOW,")
        lines.append(f"        controls: {p}_CONTROLS,")
        lines.append(f"        menus: {p}_MENUS,")
        lines.append(f"        inventory_total: {form.inventory_total},")
        lines.append(f"        skipped: {p}_SKIPPED,")
        lines.append(f"        secondary_windows: {p}_SECONDARY_WINDOWS,")
        lines.append("    },")
    lines.append("];")
    lines.append("")
    lines.append("/// Look up an extra form by inventory id (`F05`..`F63`).")
    lines.append("pub fn form(id: &str) -> Option<&'static ExtraFormSpec> {")
    lines.append("    EXTRA_FORMS.iter().find(|form| form.id == id)")
    lines.append("}")
    lines.append("")
    return "\n".join(lines)


def main() -> int:
    raw = json.loads(RAW_PATH.read_text(encoding="utf-8"))
    forms_json = json.loads((UI_FORMS / "forms.json").read_text(encoding="utf-8"))
    inv_by_id = {entry["id"]: entry for entry in forms_json["forms"]}
    translations_data = json.loads((UI_FORMS / "translations.json").read_text(encoding="utf-8"))
    translations = {
        e["key"]: e["german"] for e in translations_data.get("entries", []) if e.get("german")
    }
    reverse_de: dict[str, str] = {}
    for key, german in translations.items():
        if key and german and german not in reverse_de:
            reverse_de[german] = key
    while_lines = load_message_loop_lines()

    ids = [fid for fid in EXPECTED_IDS if fid in raw]
    assert ids == EXPECTED_IDS, (len(ids), set(EXPECTED_IDS) ^ set(raw))
    for fid in EXPECTED_IDS:
        assert fid in inv_by_id, fid
        assert raw[fid]["function"] == inv_by_id[fid]["function"], fid
    forms = [
        ExtraForm(fid, raw[fid], inv_by_id[fid], reverse_de, while_lines)
        for fid in EXPECTED_IDS
    ]

    # Sanity checks: reconciliation and coverage.
    for form in forms:
        menu_rows = sum(1 + len(m["items"]) for m in form.menus)
        assert (
            len(form.controls) + len(form.skipped) + menu_rows == form.inventory_total
        ), (form.id, len(form.controls), len(form.skipped), menu_rows, form.inventory_total)
        assert form.id in BASE_STATE_RUNS, form.id

    output = generate(forms)
    (SRC / "form_data_extra.rs").write_text(output, encoding="utf-8")

    total_controls = sum(len(f.controls) for f in forms)
    total_skipped = sum(len(f.skipped) for f in forms)
    total_menus = sum(len(f.menus) for f in forms)
    total_menu_items = sum(len(m["items"]) for f in forms for m in f.menus)
    total_inventory = sum(f.inventory_total for f in forms)
    skip_kinds: dict[str, int] = {}
    for form in forms:
        for skip in form.skipped:
            skip_kinds[skip["kind"]] = skip_kinds.get(skip["kind"], 0) + 1
    print(
        "wrote form_data_extra.rs: %d forms, %d controls, %d skipped (%s), %d menus / %d items, inventory_total %d"
        % (
            len(forms),
            total_controls,
            total_skipped,
            ", ".join(f"{k}={v}" for k, v in sorted(skip_kinds.items())),
            total_menus,
            total_menu_items,
            total_inventory,
        )
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
