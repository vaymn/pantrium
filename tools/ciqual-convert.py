#!/usr/bin/env python3
"""Converts the Anses Ciqual XML export into crates/core/data/ciqual.tsv (embedded in pantrium-core).

Usage: tools/ciqual-convert.py <dir with the Ciqual XML files> "<label>" > crates/core/data/ciqual.tsv
  e.g. tools/ciqual-convert.py ~/ciqual-2025 "Anses, Table Ciqual 2025" > crates/core/data/ciqual.tsv

Download the "XML" export from https://ciqual.anses.fr (or data.gouv.fr) and unzip it: the
directory holds alim_*.xml, alim_grp_*.xml, compo_*.xml and const_*.xml. Values are copied as
Ciqual writes them ("traces", "< 0,5", "-"): pantrium-core parses them (foods::parse_value).
Licence: Etalab Licence Ouverte 2.0, attribution required (the label is shown in the app).
Standard library only.
"""
import glob
import os
import sys
import xml.etree.ElementTree as ET

# Constituents kept, found by the start of their French name (codes may change between versions).
WANTED = {
    "kcal": "Energie, Règlement UE N° 1169/2011 (kcal/100 g)",
    "protein": "Protéines, N x facteur de Jones (g/100 g)",
    "carbs": "Glucides (g/100 g)",
    "fat": "Lipides (g/100 g)",
}


def one(directory, prefix):
    """The single XML file named <prefix>…; alim_ excludes alim_grp_."""
    files = [f for f in glob.glob(os.path.join(directory, prefix + "*.xml"))
             if prefix != "alim_" or not os.path.basename(f).startswith("alim_grp")]
    if len(files) != 1:
        sys.exit(f"expected one {prefix}*.xml in {directory}, found {files}")
    return files[0]


def rows(path, tag):
    for el in ET.parse(path).getroot().iter(tag):
        yield {c.tag: (c.text or "").strip() for c in el}


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    directory, label = sys.argv[1], sys.argv[2]

    consts = {r["const_nom_fr"]: r["const_code"] for r in rows(one(directory, "const_"), "CONST")}
    codes = {}
    for key, name in WANTED.items():
        found = [code for n, code in consts.items() if n.startswith(name)]
        if len(found) != 1:
            sys.exit(f"constituent {name!r}: found {found}")
        codes[found[0]] = key

    groups = {}
    for r in rows(one(directory, "alim_grp"), "ALIM_GRP"):
        sub = r.get("alim_ssgrp_nom_fr", "")
        groups[(r["alim_grp_code"], r.get("alim_ssgrp_code", ""))] = (
            sub if sub and sub != "-" else r["alim_grp_nom_fr"])

    values = {}
    for r in rows(one(directory, "compo_"), "COMPO"):
        key = codes.get(r["const_code"])
        if key:
            values.setdefault(r["alim_code"], {})[key] = r.get("teneur", "")

    out = [f"# source: {label}",
           "# code\tname\tgroup\tkcal\tprotein\tcarbs\tfat (per 100 g, as written by Ciqual)"]
    foods = sorted(rows(one(directory, "alim_"), "ALIM"), key=lambda r: int(r["alim_code"]))
    for r in foods:
        name = " ".join(r["alim_nom_fr"].split())
        group = groups.get((r.get("alim_grp_code", ""), r.get("alim_ssgrp_code", "")), "")
        v = values.get(r["alim_code"], {})
        fields = [r["alim_code"], name, group] + [v.get(k, "-") or "-" for k in WANTED]
        if any("\t" in f or "\n" in f for f in fields):
            sys.exit(f"unexpected tab or newline in {fields}")
        out.append("\t".join(fields))
    if len(foods) < 1000:
        sys.exit(f"only {len(foods)} foods: wrong files?")
    sys.stdout.write("\n".join(out) + "\n")


if __name__ == "__main__":
    main()
