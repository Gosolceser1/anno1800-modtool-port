#!/usr/bin/env python3
"""Generate native form tables from the authoritative AutoIt UI inventory.

Inputs (read-only):
  * `_research/ui-forms/product_form.json` (Product round 1 inventory)
  * `_research/ui-forms/forms_expanded.json` (complete forms: Farm, Factory,
    Item, Vehicle, Public)
  * `_research/ui-forms/translations.json` (German translation table, used to
    recover English labels for dynamic `GT($VAR)` captions in forms that are
    generated for the next porting wave)

Outputs (all in `crates/modtool-gui/src/`):
  * `form_data.rs`             Product (PRODUCT_*)
  * `form_data_buildings.rs`   Farm + Factory, main window + `$FACTORYEXGUI`
                               extras window (FARM_*, FACTORY_*)
  * `form_data_item.rs`        Item (ITEM_*)            -- generated, not wired yet
  * `form_data_vehicle.rs`     Vehicle (VEHICLE_*)      -- generated, not wired yet
  * `form_data_public.rs`      Public (PUBLIC_*)        -- generated, not wired yet

The tool is source-driven and generic over forms:

  * Controls are emitted in AutoIt creation order (z-order/tab order) as
    recorded by the inventory extractor. Product keeps its documented special
    ordering for the warehouse loop and the two `$IGUID` branches.
  * Kind mapping, AutoIt default/forced style rules, fonts, colours, images,
    tooltips, state, conditions and context menus are shared by every form.
  * Context menus created with `GUICtrlCreateContextMenu()` and no control
    argument attach to the last control created before them (AutoIt's implicit
    owner); this is how `$MBUILDMENUCONTEXT` gets its owner for Farm/Factory.
  * `_GUICtrlTab_SetBkColor` creates its label from the tab's display rectangle
    and its geometry is not statically resolvable in the inventory; the spec
    gets zero geometry and `Condition::TabBkColor`, and the runtime computes the
    rectangle after the tab items exist (fixed defect, see PORTING_REPORT.md).

Run: `python crates/modtool-gui/tools/gen_form_data.py`
"""

from __future__ import annotations

import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
UI_FORMS = ROOT / "_research" / "ui-forms"
SRC = Path(__file__).resolve().parents[1] / "src"

BACKCOLOR = 0xDA_CF_A7
DEFAULT_BOOKMAN = "Bookman Old Style"
DEFAULT_FACE = "MS Shell Dlg"

# AutoIt's per-control defaults and forced styles (AutoIt 3.3.14 help, "GUI
# Control Styles Appendix" / GUICtrlCreate* reference).  Values are the
# constants defined in the decoded AutoIt source (GUIDE constants at 3246,
# 6384-6387, 6553-6554, 15909, 16478, 16501-16521).
STYLE_DEFAULT = {
    "Button": 0x0,
    "Label": 0x0,
    "Checkbox": 0x3,       # BS_AUTOCHECKBOX
    "Radio": 0x9,          # BS_AUTORADIOBUTTON
    "Input": 0x80,         # ES_AUTOHSCROLL
    "Edit": 0x3010C0,      # ES_WANTRETURN|WS_VSCROLL|WS_HSCROLL|ES_AUTOVSCROLL|ES_AUTOHSCROLL
    "Combo": 0x200042,     # WS_VSCROLL|CBS_AUTOHSCROLL|CBS_DROPDOWN
    "ListView": 0xC,       # LVS_SHOWSELALWAYS|LVS_SINGLESEL
    "Pic": 0x100,          # SS_NOTIFY
    "Updown": 0x8,         # UDS_ALIGNLEFT
    "Tab": 0x0,            # $GUI_SS_DEFAULT_TAB = $TCS_TABS | $TCS_SINGLELINE = 0
    "TabItem": 0x0,        # not a window
    "Dummy": 0x0,          # not a window
    "ComboBoxEx": 0x00200002,  # _GUICtrlComboBoxEx_Create default: WS_VSCROLL|CBS_DROPDOWN
}

# Forced style bits added regardless of the explicit style argument.
STYLE_FORCED = {
    "Button": 0x10000,      # WS_TABSTOP
    "Label": 0x100,         # SS_NOTIFY | SS_LEFT
    "Checkbox": 0x10000,    # WS_TABSTOP
    "Radio": 0x10000,       # WS_TABSTOP
    "Input": 0x10000,       # WS_TABSTOP
    "Edit": 0x10004,        # ES_MULTILINE | WS_TABSTOP
    "Combo": 0x10000,       # WS_TABSTOP
    "ListView": 0x1,        # LVS_REPORT
    "Pic": 0xE | 0x200,     # SS_BITMAP | SS_CENTERIMAGE
    "Updown": 0x2,          # UDS_SETBUDDYINT
    # GUICtrlCreateTab docs: forced $TCS_TOOLTIPS, $WS_TABSTOP, $WS_CLIPSIBLINGS.
    "Tab": 0x4000 | 0x10000 | 0x02000000,
    "TabItem": 0x0,
    "Dummy": 0x0,
    # _GUICtrlComboBoxEx_Create docs: forced $WS_CHILD, $WS_TABSTOP, $WS_VISIBLE.
    "ComboBoxEx": 0x10000,
}

# Default ex-style when the source passes -1.
EXSTYLE_DEFAULT = {
    "Button": 0x100,        # WS_EX_WINDOWEDGE
    "Input": 0x200,         # WS_EX_CLIENTEDGE
    "Edit": 0x200,          # WS_EX_CLIENTEDGE
    "Combo": 0x200,         # WS_EX_CLIENTEDGE
    "ListView": 0x200,      # WS_EX_CLIENTEDGE (+ LVS_EX_FULLROWSELECT via LVM)
    "ComboBoxEx": 0x0,      # _GUICtrlComboBoxEx_Create default $iExStyle = 0
}

# AutoIt's default background colour for controls created after
# `GUICtrlSetDefBkColor($C_BACKCOLOR)` in the form's creation function, and the
# kinds it is applied to by the port (AutoIt leaves label/static backgrounds
# transparent over the same window colour).
DEF_BKCOLOR_KINDS = {"Button", "Input", "Edit", "Combo", "ListView"}

# English labels for the `$POP_XMLTAGS` entries used as tooltips by
# PRODPOPCREATE (62981-63105).
POP_TOOLTIP_EN = {
    "I0173": "Luxury",
    "I0181": "Residents",
    "I0185": "Happiness",
    "I0183": "Coins",
    "I0187": "Full effect from",
    "I0189": "No demand until",
    "I0191": "Heat",
    "I0193": "High-rise upgrade",
    "I0195": "RequiredToBeBuilding",
}

# Sentence-level English for tooltips whose German text has no translation key
# in the inventory (wrapper tips constructed from the control's own caption).
CAPTION_TOOLTIP_EN = {
    "I0218": "Old World",
    "I0219": "New World",
    "I0220": "The Arctic",
    "I0221": "Enbesa",
}

# Product-only text corrections for literals whose source expression is a
# German-only key or whose label was renamed in the inventory.
PRODUCT_TEXT_OVERRIDES = {
    "I0166": ("GUID", "GUID"),
    "I0170": ("Name", "Name"),
    "I0035": ("Unhide at", "Zeige bei"),
    "I0036": ("Unlock at", "Aktiv bei"),
    "I0137": ("Expedition Bonus", "Expeditionsboni"),
    "I0138": ("Morale", "Moral"),
    "I0195": ("RequiredToBeBuilding", "RequiredToBeBuilding"),
    "I0051": ("List|ID|Pos", "List|ID|Pos"),
}

IDENT_RE = re.compile(r"\$?([A-Za-z_][A-Za-z0-9_]*)\s*\[(\d+)\]")


def parse_autoit_expr_en(expr: str | None, fallback: str) -> str:
    """Evaluate the English form of a literal/translation AutoIt expression.

    `GUI_TRANSLATE("x")` / `GT("x")` evaluate to `x`; string literal
    concatenation with `&` is joined.  Returns `fallback` for dynamic
    expressions (`$VAR[...]`, empty expressions, ...).
    """
    if not expr:
        return fallback
    s = expr.strip()
    if s.startswith("(") and s.endswith(")"):
        s = s[1:-1].strip()
    s = re.sub(r'(?:GUI_TRANSLATE|GT)\s*\(\s*("(?:[^"]|"")*")\s*\)', r"\1", s)
    literals = re.findall(r'"((?:[^"]|"")*)"', s)
    if not literals:
        return fallback
    residue = re.sub(r'"(?:[^"]|"")*"', "", s)
    residue = residue.replace("&", "").replace("(", "").replace(")", "").strip()
    if residue:
        return fallback
    return "".join(literals).replace('""', '"')


def rust_str(value: str | None) -> str:
    if not value:
        return '""'
    out = value.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n").replace("\r", "").replace("\t", "\\t")
    return f'"{out}"'


# ---------------------------------------------------------------------------
# Inventory access and shared resolution rules
# ---------------------------------------------------------------------------


class Form:
    def __init__(self, name: str, prefix: str, out_file: str, controls: list, form_create: list, translations: dict):
        self.name = name
        self.prefix = prefix
        self.out_file = out_file
        self.controls = controls
        self.form_create = form_create
        self.translations = translations
        self.reverse_de = {}
        for key, german in translations.items():
            if key and german and german not in self.reverse_de:
                self.reverse_de[german] = key

    # -- creation order ---------------------------------------------------
    def ordered_controls(self) -> list:
        if self.name != "Product":
            return [c for c in self.controls if c["kind"] not in ("ContextMenu", "MenuItem")]
        controls = self.controls

        def within(func: str):
            rows = [c for c in controls if c["function"] == func and c["kind"] not in ("ContextMenu", "MenuItem")]
            if func == "FARMCREATEWAREHOUSE":
                prefix = [c for c in rows if not (c.get("var") or "").startswith(("$MENUARR", "$MENUMARKERARR"))]
                buttons = {int(m.group(2)): c for c in rows if (m := IDENT_RE.match(c.get("var") or "")) and m.group(1) == "MENUARR"}
                markers = {int(m.group(2)): c for c in rows if (m := IDENT_RE.match(c.get("var") or "")) and m.group(1) == "MENUMARKERARR"}
                interleaved = []
                for i in sorted(buttons):
                    interleaved.append(buttons[i])
                    if i in markers:
                        interleaved.append(markers[i])
                return prefix + interleaved
            if func == "PRODPOPCREATE":
                return sorted(rows, key=lambda c: (c["source_line"], c["instance_id"]))
            return rows

        direct = [c for c in controls if c["function"] == "CREATEPRODUCTGUI" and c["kind"] not in ("ContextMenu", "MenuItem")]
        first_direct = [c for c in direct if c["source_line"] < 57620]
        rest_direct = [c for c in direct if c["source_line"] >= 57620]
        ordered = (
            within("CREATEBACKGROUND")
            + first_direct
            + within("CREATETRIGGERGUI")
            + within("FARMCREATEWAREHOUSE")
            + within("CREATEDEFBUTTONS")
            + within("CREATEEXPEDITIONGUI")
            + within("CREATESTANDARDOBJECTGUI")
            + within("PRODPOPCREATE")
            + rest_direct
        )
        expected = len(direct) + sum(
            len(within(f)) for f in ["CREATEBACKGROUND", "CREATETRIGGERGUI", "FARMCREATEWAREHOUSE", "CREATEDEFBUTTONS", "CREATEEXPEDITIONGUI", "CREATESTANDARDOBJECTGUI", "PRODPOPCREATE"]
        )
        assert len(ordered) == expected, (len(ordered), expected)
        seen = {c["instance_id"] for c in ordered}
        assert seen == {c["instance_id"] for c in controls if c["kind"] not in ("ContextMenu", "MenuItem")}, "creation order lost controls"
        return ordered

    # -- text --------------------------------------------------------------
    def text(self, control, kind: str) -> tuple[str, str]:
        t = control["text"]
        expr = t.get("expr")
        final = t.get("final") or ""
        status = t.get("status")
        if kind == "Pic":
            return "", ""
        if status in ("empty", "none"):
            return "", ""
        en = parse_autoit_expr_en(expr, "")
        de = final
        if status == "literal":
            # Plain literal text (not translated) is identical in both languages.
            if en:
                de = en
            elif final:
                en = final
            return en, de
        if not en:
            # Dynamic caption such as GT($TAGS[$T]). Product's inventory carries
            # the English key for these; other forms only the German caption, so
            # recover the English key from the original translation table.
            if self.name == "Product":
                en = t.get("key") or self.reverse_de.get(final, "")
            else:
                en = self.reverse_de.get(final, "") or t.get("key") or ""
        if not en:
            en = final
        if self.name == "Product" and control["instance_id"] in PRODUCT_TEXT_OVERRIDES:
            en, de = PRODUCT_TEXT_OVERRIDES[control["instance_id"]]
        return en, de

    def final_tooltip(self, control) -> tuple[str, str, str]:
        last = None
        for prop in control.get("props", []) + control.get("init_props", []):
            if prop["kind"] == "GUICtrlSetTip":
                last = prop
        if last is None:
            return "", "", ""
        resolved = last.get("resolved", {})
        de = resolved.get("text") if isinstance(resolved.get("text"), str) else ""
        key = resolved.get("text_key") if isinstance(resolved.get("text_key"), str) else ""
        args = last.get("args_expr") or []
        expr = args[-1] if args else None
        en = parse_autoit_expr_en(expr, "") if isinstance(expr, str) else ""
        cid = control["instance_id"]
        # These maps are Product-specific (instance ids repeat across forms).
        if self.name == "Product":
            if cid in CAPTION_TOOLTIP_EN:
                en = CAPTION_TOOLTIP_EN[cid]
            if cid in POP_TOOLTIP_EN:
                en = POP_TOOLTIP_EN[cid]
        if not en and key:
            en = key
        if not en:
            en = de
        return en, de, key

    def final_image(self, control) -> tuple[str, list[str], bool]:
        images = control.get("final_images") or []
        files = [im.get("file") for im in images if im.get("file")]
        dynamic = any(im.get("dynamic") for im in images)
        last = None
        for prop in control.get("props", []) + control.get("init_props", []):
            if prop["kind"] == "GUICtrlSetImage":
                img = prop.get("resolved", {}).get("image", {})
                if img.get("file"):
                    last = img["file"]
                elif img.get("dynamic"):
                    dynamic = True
        if control.get("var") == "$BTSWITCHLANG":
            return "", files, True
        if last:
            return last, files, dynamic
        if files:
            return files[0], files, dynamic
        return "", files, dynamic

    # -- fonts -------------------------------------------------------------
    def base_font(self, control) -> tuple[float, int, str]:
        """Default font at the moment the control is created.

        GUISetFont changes only affect controls created *after* the call in the
        same window. Helper functions are called at a specific point of the
        creation sequence even though their source lines live elsewhere in the
        file, so the rules are keyed by function/window (from the call sites in
        CREATEFARMGUI 62891-62946, CREATEFACTORYGUI 62788-62890 and
        CREATEINCIDENTINFECTABLEGUI 62635-62709).
        """
        func = control["function"]
        line = control["source_line"]
        window = control.get("window", "")
        name = self.name
        if name in ("Product", "Farm", "Factory"):
            if func == "CREATEBACKGROUND":
                return 8.5, 400, DEFAULT_FACE
            if name == "Product":
                return 10.0, 400, DEFAULT_BOOKMAN
            if window == "$FACTORYEXGUI":
                if func == "CREATEWINDOW":
                    return 8.5, 400, DEFAULT_FACE
                if func == "CREATEINCIDENTINFECTABLEGUI":
                    # GUISetFont(9, 400, 0, $G_LVFONT) at 62648; the top_clear
                    # picture at 62643 is created before it.
                    if line < 62648:
                        return 8.5, 400, DEFAULT_FACE
                    return 9.0, 400, DEFAULT_BOOKMAN
                return 9.0, 400, DEFAULT_BOOKMAN
            return 10.0, 400, DEFAULT_BOOKMAN
        if name == "Item":
            if func == "CREATEBACKGROUND":
                return 8.5, 400, DEFAULT_FACE
            # GUISetFont(10) 61818; GUISetFont($ITEMGUI, 9) 61868.
            if func == "CREATEITEMGUI" and line > 61868:
                return 9.0, 400, DEFAULT_BOOKMAN
            return 10.0, 400, DEFAULT_BOOKMAN
        # Vehicle: GUISetFont(9) at 61515 before CREATEBACKGROUND.
        # Public:  GUISetFont(9) at 61088 before CREATEBACKGROUND.
        return 9.0, 400, DEFAULT_BOOKMAN

    def final_font(self, control, kind: str) -> tuple[float, int, str]:
        pt, weight, face = self.base_font(control)
        last = None
        for prop in control.get("props", []) + control.get("init_props", []):
            if prop["kind"] == "GUICtrlSetFont":
                last = prop.get("resolved", {})
        if last:
            size = last.get("size")
            if isinstance(size, (int, float)):
                pt = float(size)
            w = last.get("weight")
            if isinstance(w, (int, float)):
                weight = int(w)
            f = last.get("font")
            if isinstance(f, str) and f:
                face = f
        return pt, weight, face

    # -- colours -----------------------------------------------------------
    def final_colors(self, control, kind: str, function: str, line: int) -> tuple[int, int]:
        fg = -1
        bg = -3  # default
        for prop in control.get("props", []) + control.get("init_props", []):
            color = (prop.get("resolved", {}).get("color") or {})
            value = color.get("value")
            if not isinstance(value, int):
                continue
            if prop["kind"] == "GUICtrlSetColor":
                fg = value
            elif prop["kind"] == "GUICtrlSetBkColor":
                bg = value
        # GUISetBkColor/GUICtrlSetDefBkColor at the end of the creation
        # function: controls created afterwards inherit $C_BACKCOLOR.
        def_bk = {
            "Product": ("CREATEPRODUCTGUI", 57631),
            "Farm": ("CREATEFARMGUI", 62927),
            "Factory": ("CREATEFACTORYGUI", 62838),
            "Public": ("CREATEPUBLICGUI", 61146),
            "Vehicle": ("CREATEVEHICLEGUI", 61685),
        }.get(self.name)
        if bg == -3 and def_bk and function == def_bk[0] and line > def_bk[1] and kind in DEF_BKCOLOR_KINDS:
            bg = BACKCOLOR
        return fg, bg

    def condition(self, control) -> str:
        conds = control.get("condition") or []
        joined = " ".join(conds)
        if "IsArray($ATABPOS)" in joined:
            return "TabBkColor"
        if "$G_MANUAL_GUID" in joined:
            return "ManualGuidButton" if "Not(" in joined else "ManualGuidInput"
        return "None"

    # -- menus -------------------------------------------------------------
    def menus(self) -> list:
        menus = []
        current = None
        last_var = ""
        for c in self.controls:
            if c["kind"] == "ContextMenu":
                parent = c.get("parent") or {}
                owner = parent.get("var") or parent.get("expr") or ""
                if not owner:
                    # GUICtrlCreateContextMenu() with no argument attaches to
                    # the last control created in the active GUI (AutoIt docs).
                    owner = last_var or "$GUI"
                current = {"var": c.get("var") or "", "owner": owner, "items": [], "line": c["source_line"]}
                menus.append(current)
            elif c["kind"] == "MenuItem" and current is not None:
                t = c["text"]
                expr = t.get("expr")
                en = parse_autoit_expr_en(expr, "")
                de = t.get("final") or ""
                if not expr or expr.strip() == '""':
                    en, de = "", ""
                elif not en:
                    en = t.get("key") or t.get("final") or ""
                disabled = False
                for prop in c.get("props", []) + c.get("init_props", []):
                    if prop["kind"] != "GUICtrlSetState":
                        continue
                    names = (prop.get("resolved", {}).get("state", {}) or {}).get("names", []) or []
                    if "$GUI_DISABLE" in names:
                        disabled = True
                    elif "$GUI_ENABLE" in names:
                        disabled = False
                current["items"].append({
                    "var": c.get("var") or "",
                    "en": en,
                    "de": de,
                    "line": c["source_line"],
                    "separator": en == "",
                    "disabled": disabled and en != "",
                })
            elif c["kind"] not in ("ContextMenu", "MenuItem"):
                if c.get("var"):
                    last_var = c["var"]
        return menus


def load_translations() -> dict:
    path = UI_FORMS / "translations.json"
    if not path.is_file():
        return {}
    data = json.loads(path.read_text(encoding="utf-8"))
    return {e["key"]: e["german"] for e in data.get("entries", []) if e.get("german")}


def load_form(name: str, prefix: str, out_file: str, translations: dict) -> Form:
    if name == "Product":
        data = json.loads((UI_FORMS / "product_form.json").read_text(encoding="utf-8"))
        controls = data["controls"]
        form_create = [data["form"]]
    else:
        data = json.loads((UI_FORMS / "forms_expanded.json").read_text(encoding="utf-8"))
        form = data["forms"][name]
        controls = form["controls"]
        form_create = form["form_create"]
    return Form(name, prefix, out_file, controls, form_create, translations)


# ---------------------------------------------------------------------------
# Emission
# ---------------------------------------------------------------------------


def state_of(control) -> tuple[bool, bool, bool]:
    visible, enabled, checked = True, True, False
    for prop in control.get("props", []) + control.get("init_props", []):
        if prop["kind"] != "GUICtrlSetState":
            continue
        names = (prop.get("resolved", {}).get("state", {}) or {}).get("names", []) or []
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


def control_row(form: Form, c, in_extras: bool) -> str:
    kind = c["kind"]
    cid = c["instance_id"]
    line = c["source_line"]
    func = c["function"]
    in_extras = in_extras or c.get("window") == "$FACTORYEXGUI"
    var = c.get("var") or ""
    text_en, text_de = form.text(c, kind)
    x = c["x"].get("value")
    y = c["y"].get("value")
    w = c["w"].get("value")
    h = c["h"].get("value")
    rect = (int(x or 0), int(y or 0), int(w or 0), int(h or 0))
    style = c["style"].get("value")
    style_value = int(style) if isinstance(style, (int, float)) else -1
    style_expr = c["style"].get("expr") or ""
    exstyle = c["exstyle"].get("value")
    exstyle_value = int(exstyle) if isinstance(exstyle, (int, float)) else -1
    exstyle_expr = c["exstyle"].get("expr") or ""
    parent = (c.get("parent") or {}).get("var") or ""
    image, images, dynamic = form.final_image(c)
    en_tip, de_tip, tip_key = form.final_tooltip(c)
    pt, weight, face = form.final_font(c, kind)
    fg, bg = form.final_colors(c, kind, func, line)
    visible, enabled, checked = state_of(c)
    condition = form.condition(c)
    init = c.get("init_props") or []
    init_kinds = [p["kind"] for p in init]
    init_lines = [p["line"] for p in init]
    return (
        "    ControlSpec { instance: %s, line: %d, function: %s, kind: Kind::%s, var: %s, "
        "text_key: %s, text_en: %s, text_de: %s, rect: Rect { x: %d, y: %d, w: %d, h: %d }, "
        "style_value: %d, style_expr: %s, exstyle_value: %d, exstyle_expr: %s, parent: %s, "
        "image: %s, images: &[%s], dynamic_image: %s, tooltip_key: %s, tooltip_en: %s, tooltip_de: %s, "
        "font: FontSpec { pt: %s, weight: %d, face: %s }, fg: %d, bg: %d, "
        "visible: %s, enabled: %s, checked: %s, condition: Condition::%s, "
        "init_kinds: &[%s], init_lines: &[%s] },"
        % (
            rust_str(cid), line, rust_str(func), kind, rust_str(var),
            rust_str(c["text"].get("key") or ""), rust_str(text_en), rust_str(text_de),
            rect[0], rect[1], rect[2], rect[3],
            style_value, rust_str(style_expr), exstyle_value, rust_str(exstyle_expr), rust_str(parent),
            rust_str(image), ", ".join(rust_str(f) for f in images), "true" if dynamic else "false",
            rust_str(tip_key), rust_str(en_tip), rust_str(de_tip),
            repr(pt), weight, rust_str(face), fg, bg,
            "true" if visible else "false", "true" if enabled else "false", "true" if checked else "false",
            condition,
            ", ".join(rust_str(k) for k in init_kinds),
            ", ".join(str(l) for l in init_lines),
        )
    )


def emit_window(lines: list[str], const_name: str, record, *, color_key: int, background: int, comment: str) -> None:
    title = (record.get("title") or {}).get("value")
    width = (record.get("width") or {}).get("value") or 0
    height = (record.get("height") or {}).get("value") or 0
    style = (record.get("style") or {}).get("value") or 0
    exstyle = (record.get("exstyle") or {}).get("value") or 0
    function = record.get("function") or ""
    line = record.get("line") or 0
    style_u32 = style & 0xFFFFFFFF
    exstyle_u32 = exstyle & 0xFFFFFFFF
    lines.append("#[rustfmt::skip]")
    lines.append(f"pub const {const_name}: crate::form::WindowSpec = crate::form::WindowSpec {{")
    lines.append(f"    title: {rust_str(title or '')},")
    lines.append(f"    width: {width},")
    lines.append(f"    height: {height},")
    lines.append(f"    style: 0x{style_u32:08X}, // {comment}")
    lines.append(f"    exstyle: 0x{exstyle_u32:08X},")
    lines.append(f"    color_key: 0x{color_key:08X},")
    lines.append(f"    background: 0x{background:08X},")
    lines.append(f"    function: {rust_str(function)},")
    lines.append(f"    source_line: {line},")
    lines.append("};")
    lines.append("")


def emit_controls(lines: list[str], const_name: str, form: Form, ordered: list[str] | None = None) -> None:
    lines.append("#[rustfmt::skip]")
    lines.append(f"pub const {const_name}: &[ControlSpec] = &[")
    controls = ordered if ordered is not None else form.ordered_controls()
    for c in controls:
        lines.append(control_row(form, c, c.get("window") == "$FACTORYEXGUI"))
    lines.append("];")
    lines.append("")


def emit_menus(lines: list[str], const_name: str, menus: list) -> None:
    lines.append("#[rustfmt::skip]")
    lines.append(f"pub const {const_name}: &[MenuSpec] = &[")
    for m in menus:
        items = ", ".join(
            "MenuItemSpec { var: %s, text_en: %s, text_de: %s, line: %d, separator: %s, disabled: %s }"
            % (
                rust_str(it["var"]), rust_str(it["en"]), rust_str(it["de"]), it["line"],
                "true" if it["separator"] else "false",
                "true" if it["disabled"] else "false",
            )
            for it in m["items"]
        )
        lines.append(
            "    MenuSpec { var: %s, owner: %s, line: %d, items: &[%s] },"
            % (rust_str(m["var"]), rust_str(m["owner"]), m["line"], items)
        )
    lines.append("];")
    lines.append("")


def header(lines: list[str], sources: str, forms: str) -> None:
    lines.append("// @generated by tools/gen_form_data.py from " + sources)
    lines.append("// (source: _research/autoit/AssetEditor.decoded.au3, hash 0D2723C6...EF22F716).")
    lines.append("// Do not edit by hand; rerun `python crates/modtool-gui/tools/gen_form_data.py`.")
    lines.append("//")
    lines.append("// " + forms)
    lines.append("// Entries are in AutoIt creation order (z-order / tab order). German text is the")
    lines.append("// original trans_ger.xml translation; English is the AutoIt source key. Fonts/colors")
    lines.append("// are the final values after creation props and editor-init props. TabItem/Dummy rows")
    lines.append("// are bookkeeping controls without a Win32 window (TabItem text = page boundary; an")
    lines.append("// empty text closes the tab structure, exactly like GUICtrlCreateTabItem(\"\")).")
    lines.append("")
    lines.append("use crate::form::{Condition, ControlSpec, FontSpec, Kind, MenuItemSpec, MenuSpec, Rect};")
    lines.append("")


def generate_product(form: Form, translations: dict) -> str:
    lines: list[str] = []
    header(lines, "_research/ui-forms/product_form.json",
           "Product form (CREATEPRODUCTGUI 57604-57721 + helpers; 228 inventory instances).")
    record = form.form_create[0]
    # _WinAPI_SetLayeredWindowAttributes($PRODUCTGUI, 16711935) at 57697;
    # GUISetBkColor(14340007) at 57631.
    emit_window(lines, "PRODUCT_WINDOW", record, color_key=0x00FF00FF, background=BACKCOLOR,
                comment="WS_POPUP")
    emit_controls(lines, "PRODUCT_CONTROLS", form)
    emit_menus(lines, "PRODUCT_MENUS", form.menus())
    lines.append("/// Number of control instances in the Product form inventory (228 = 209 child")
    lines.append("/// controls + 2 context menus + 17 menu items).")
    lines.append(f"pub const PRODUCT_INVENTORY_TOTAL: usize = {len(form.controls)};")
    lines.append("")
    return "\n".join(lines) + "\n"


def generate_pending(form: Form, translations: dict) -> str:
    lines: list[str] = []
    header(lines, "_research/ui-forms/forms_expanded.json",
           f"{form.name} form generated for the next porting wave (inventory instances: {len(form.controls)}).\n"
           "// The form table is complete and compiled; the {0} editor runtime is not wired yet.".format(form.name))
    record = form.form_create[0]
    emit_window(lines, f"{form.prefix}_WINDOW", record, color_key=0x00FF00FF, background=BACKCOLOR,
                comment="WS_POPUP")
    emit_controls(lines, f"{form.prefix}_CONTROLS", form)
    emit_menus(lines, f"{form.prefix}_MENUS", form.menus())
    lines.append(f"/// Number of inventory instances for the {form.name} form.")
    lines.append(f"pub const {form.prefix}_INVENTORY_TOTAL: usize = {len(form.controls)};")
    lines.append("")
    return "\n".join(lines) + "\n"


def main() -> int:
    translations = load_translations()
    product = load_form("Product", "PRODUCT", "form_data.rs", translations)
    farm = load_form("Farm", "FARM", "form_data_buildings.rs", translations)
    factory = load_form("Factory", "FACTORY", "form_data_buildings.rs", translations)
    item = load_form("Item", "ITEM", "form_data_item.rs", translations)
    vehicle = load_form("Vehicle", "VEHICLE", "form_data_vehicle.rs", translations)
    public = load_form("Public", "PUBLIC", "form_data_public.rs", translations)

    # Sanity: table totals and kind counts mirror the inventory.
    for form in (product, farm, factory, item, vehicle, public):
        ordered = form.ordered_controls()
        children = [c for c in ordered if c["kind"] not in ("ContextMenu", "MenuItem")]
        expected_children = [c for c in form.controls if c["kind"] not in ("ContextMenu", "MenuItem")]
        assert len(children) == len(expected_children), f"{form.name}: creation order lost controls"
        assert {c["instance_id"] for c in children} == {c["instance_id"] for c in expected_children}

    # Farm/Factory main tables must contain only the main window; extras are
    # emitted separately as FARM_EXTRAS_CONTROLS / FACTORY_EXTRAS_CONTROLS.
    def split_windows(form: Form):
        ordered = form.ordered_controls()
        main = [c for c in ordered if c.get("window") != "$FACTORYEXGUI"]
        extras = [c for c in ordered if c.get("window") == "$FACTORYEXGUI"]
        return main, extras

    # Emit Product.
    (SRC / product.out_file).write_text(generate_product(product, translations), encoding="utf-8")

    # Emit buildings with window-split tables.
    lines: list[str] = []
    header(lines, "_research/ui-forms/forms_expanded.json",
           "Farm (360 inventory instances) and Factory (359) native Win32 forms + shared\n"
           "// $FACTORYEXGUI incident/extras window (60 instances) from CREATEFARMGUI 62891-62946,\n"
           "// CREATEFACTORYGUI 62788-62890, CREATEINCIDENTINFECTABLEGUI 62635-62709 and helpers.")
    for name in ("Farm", "Factory"):
        form = farm if name == "Farm" else factory
        prefix = form.prefix
        main_controls, extras_controls = split_windows(form)
        emit_controls(lines, f"{prefix}_CONTROLS", form, main_controls)
        emit_menus(lines, f"{prefix}_MENUS", form.menus())
        lines.append(f"/// Number of inventory instances for the {name} editor (main + shared extras")
        lines.append("/// window controls + 3 context menus + 26 menu items).")
        lines.append(f"pub const {prefix}_INVENTORY_TOTAL: usize = {len(form.controls)};")
        lines.append("")
        lines.append(f"/// Controls of the shared `$FACTORYEXGUI` Extras window for {name}.")
        lines.append("/// The tab control's page controls are hidden/shown by the runtime; TabItem rows")
        lines.append("/// carry no HWND (empty text at the end closes the tab structure).")
        emit_controls(lines, f"{prefix}_EXTRAS_CONTROLS", form, extras_controls)
    for name in ("Farm", "Factory"):
        form = farm if name == "Farm" else factory
        prefix = form.prefix
        main = next(w for w in form.form_create if w.get("var") != "$FACTORYEXGUI")
        emit_window(lines, f"{prefix}_WINDOW", main, color_key=0x00FF00FF, background=BACKCOLOR,
                    comment="WS_POPUP")
        extras = next(w for w in form.form_create if w.get("var") == "$FACTORYEXGUI")
        lines.append("// $FACTORYEXGUI: GUICreate(\"\", 362, 372, $G_GUI_X + 619, $G_GUI_Y + 160,")
        lines.append("// $WS_POPUP, $WS_EX_LAYERED, $PARENT). The source never calls")
        lines.append("// _WinAPI_SetLayeredWindowAttributes on this window; with WS_EX_LAYERED and no")
        lines.append("// attributes Windows would not show it. The runtime sets LWA_ALPHA=255 so the")
        lines.append("// Extras dialog is visible (deliberate defect fix, see PORTING_REPORT.md).")
        emit_window(lines, f"{prefix}_EXTRAS_WINDOW", extras, color_key=0x00000000, background=BACKCOLOR,
                    comment="WS_POPUP (extras; LWA_ALPHA=255, no colour key)")
    (SRC / "form_data_buildings.rs").write_text("\n".join(lines) + "\n", encoding="utf-8")

    # Emit pending forms for the next wave.
    for form in (item, vehicle, public):
        (SRC / form.out_file).write_text(generate_pending(form, translations), encoding="utf-8")

    print(
        "wrote form_data.rs (%d controls, %d menu items), form_data_buildings.rs (Farm %d + %d extras, Factory %d + %d extras), "
        "form_data_item.rs (%d), form_data_vehicle.rs (%d), form_data_public.rs (%d)"
        % (
            len(product.controls) - sum(1 for c in product.controls if c["kind"] in ("ContextMenu", "MenuItem")),
            sum(len(m["items"]) for m in product.menus()),
            len(split_windows(farm)[0]), len(split_windows(farm)[1]),
            len(split_windows(factory)[0]), len(split_windows(factory)[1]),
            len(item.controls), len(vehicle.controls), len(public.controls),
        )
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
