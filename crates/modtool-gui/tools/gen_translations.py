#!/usr/bin/env python3
"""Writes `src/program/translations_data.rs` from the German dictionary of the
original, `ModTool_5.5/ModTool/local/trans_ger.xml`.

`CREATEGUITRANS` (44195) takes the first `<trans>` when a `<gui>` text appears
more than once. Texts without a translation are left out: `GUI_TRANSLATE` gives
them back unchanged. A literal `\\n` stays; `form::translate` turns it into a
line break, like `GUI_TRANSLATE` (51879).
"""
from pathlib import Path
import xml.etree.ElementTree as ET

ROOT = Path(__file__).resolve().parents[3]
SOURCE = ROOT / "ModTool_5.5" / "ModTool" / "local" / "trans_ger.xml"
OUT = Path(__file__).resolve().parents[1] / "src" / "program" / "translations_data.rs"


def escape(text: str) -> str:
    for char, code in (("\\", "\\\\"), ('"', '\\"'), ("\r", ""), ("\n", "\\n"), ("\t", "\\t")):
        text = text.replace(char, code)
    return text


entries: dict[str, str] = {}
for item in ET.parse(SOURCE).getroot().findall("Item"):
    entries.setdefault(item.findtext("gui") or "", item.findtext("trans") or "")

lines = [
    "// Written by tools/gen_translations.py; do not edit by hand.",
    "",
    "/// The German dictionary of the original (`local/trans_ger.xml`), sorted by the",
    "/// English text.",
    "#[rustfmt::skip]",
    "pub const TR_DE: &[(&str, &str)] = &[",
]
for key, german in sorted(entries.items()):
    if key and german and german != key:
        lines.append(f'    ("{escape(key)}", "{escape(german)}"),')
lines += ["];", ""]
OUT.write_text("\n".join(lines), encoding="utf-8", newline="\n")
print(f"{OUT.name}: {len(lines) - 8} texts")
