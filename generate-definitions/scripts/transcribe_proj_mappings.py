#!/usr/bin/env python3
"""Transcribe PROJ's method/parameter mapping tables to Rust.

Generates two files from three PROJ source files (MIT):
  - src/iso19111/operation/parammappings.cpp      (GDAL WKT1 and PROJ names)
  - src/iso19111/operation/esriparammappings.cpp  (ESRI WKT1 names)
  - src/proj_constants.h                          (EPSG name/code constants)

  ../../src/wkt1/mappings_data.rs         WKT1 name -> EPSG name
  ../../src/proj_string/mappings_data.rs  EPSG name -> PROJ string name

Usage:
  python3 transcribe_proj_mappings.py <path-to-PROJ-checkout>

Record the PROJ commit used in the generated header when regenerating.
"""

import re
import sys
from pathlib import Path

PROJ_COMMIT = "71eb06bfa597ed1e6d673723fc509e7604fe72af"


def strip_line_comments(src: str) -> str:
    """Remove // comments, respecting string literals."""
    out_lines = []
    for line in src.split("\n"):
        in_str = False
        i = 0
        while i < len(line):
            ch = line[i]
            if in_str:
                if ch == "\\":
                    i += 1
                elif ch == '"':
                    in_str = False
            elif ch == '"':
                in_str = True
            elif ch == "/" and line[i : i + 2] == "//":
                line = line[:i]
                break
            i += 1
        out_lines.append(line)
    return "\n".join(out_lines)


def load_constants(proj_root: Path) -> dict[str, str]:
    src = (proj_root / "src/proj_constants.h").read_text()
    src = re.sub(r"\\\s*\n\s*", " ", src)  # join line continuations
    consts = {}
    # Values may be adjacent C string literals ("a " "b") after joining
    # line continuations.
    for m in re.finditer(
        r'#define\s+([A-Z][A-Z0-9_]+)\s+((?:"[^"]*"\s*)+|\d+)\s*$', src, re.M
    ):
        val = m.group(2).strip()
        if val.startswith('"'):
            val = "".join(re.findall(r'"([^"]*)"', val))
        consts[m.group(1)] = val
    return consts


def rs_str(s: str) -> str:
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'


def resolve(tok: str, consts: dict[str, str], local: dict[str, str]) -> str | None:
    tok = tok.strip()
    if tok == "nullptr":
        return None
    if tok.startswith('"'):
        return tok.strip('"')
    if re.fullmatch(r"\d+", tok):
        return tok
    if tok in consts:
        return consts[tok]
    if tok in local:
        return local[tok]
    raise KeyError(f"unresolved token: {tok}")


def split_entries(body: str) -> list[str]:
    """Split a C array initializer body into top-level {...} entries."""
    entries, depth, start = [], 0, None
    for i, ch in enumerate(body):
        if ch == "{":
            if depth == 0:
                start = i + 1
            depth += 1
        elif ch == "}":
            depth -= 1
            if depth == 0:
                entries.append(body[start:i])
    return entries


def split_fields(entry: str) -> list[str]:
    """Split one entry into fields at top-level commas (strings may contain commas)."""
    fields, buf, in_str, depth = [], "", False, 0
    i = 0
    while i < len(entry):
        ch = entry[i]
        if in_str:
            buf += ch
            if ch == '"' and entry[i - 1] != "\\":
                in_str = False
        elif ch == '"':
            in_str = True
            buf += ch
        elif ch in "({[":
            depth += 1
            buf += ch
        elif ch in ")}]":
            depth -= 1
            buf += ch
        elif ch == "," and depth == 0:
            fields.append(buf.strip())
            buf = ""
        else:
            buf += ch
        i += 1
    if buf.strip():
        fields.append(buf.strip())
    return fields


def array_body(src: str, decl_re: str) -> dict[str, str]:
    """Find all `<decl> name[] = { ... };` and return name -> body."""
    out = {}
    for m in re.finditer(decl_re + r"\s+(\w+)\[\]\s*=?\s*\{", src):
        name, start = m.group(1), m.end()
        depth = 1
        i = start
        while depth > 0:
            if src[i] == "{":
                depth += 1
            elif src[i] == "}":
                depth -= 1
            i += 1
        out[name] = src[start : i - 1]
    return out


UNIT_TYPES = {
    "common::UnitOfMeasure::Type::ANGULAR": "Angular",
    "common::UnitOfMeasure::Type::LINEAR": "Linear",
    "common::UnitOfMeasure::Type::SCALE": "Scale",
    "common::UnitOfMeasure::Type::NONE": "None_",
    "common::UnitOfMeasure::Type::UNKNOWN": "None_",
    "common::UnitOfMeasure::Type::TIME": "None_",
}


def transcribe_gdal(
    src: str, consts: dict[str, str], out: list[str], out_proj: list[str]
) -> None:
    # Local string constants defined at the top of parammappings.cpp: the
    # WKT1_* names and the PROJ parameter names (lat_0, lon_0, ...).
    local = {
        m.group(1): m.group(2)
        for m in re.finditer(r'const char \*(\w+) = "([^"]+)";', src)
    }

    # Named ParamMapping constants:
    # name -> (epsg_name, epsg_code, wkt1_name, unit_type, proj_name)
    params = {}
    for m in re.finditer(
        r"(?:static )?const ParamMapping (\w+) = \{([^;]+)\};", src, re.S
    ):
        f = split_fields(re.sub(r"\s+", " ", m.group(2)))
        epsg_name = resolve(f[0], consts, local)
        epsg_code = resolve(f[1], consts, local)
        wkt1_name = resolve(f[2], consts, local)
        unit = UNIT_TYPES[f[3]]
        proj_name = resolve(f[4], consts, local)
        params[m.group(1)] = (epsg_name, int(epsg_code), wkt1_name, unit, proj_name)

    # Param list arrays: `static const ParamMapping *const listname[] = {...}`
    lists = {}
    for name, body in array_body(src, r"const ParamMapping \*const").items():
        lists[name] = [
            t.strip().lstrip("&")
            for t in body.split(",")
            if t.strip() and t.strip() != "nullptr"
        ]

    # Method mappings array.
    methods_body = array_body(src, r"static const MethodMapping")[
        "gProjectionMethodMappings"
    ]
    n = 0
    out.append(
        "pub(crate) static GDAL_METHODS: &[MethodMapping] = &[\n"
    )
    # EPSG name -> PROJ string name. PROJ uses the first entry matching a
    # method, so only the first of the entries sharing a name and code is
    # kept (they differ in their WKT1 name only). Methods without a PROJ
    # equivalent are kept, to tell them apart from unknown methods.
    n_proj = 0
    seen_proj = set()
    out_proj.append("pub(crate) static PROJ_METHODS: &[ProjMethodMapping] = &[\n")
    for entry in split_entries(methods_body):
        f = split_fields(re.sub(r"\s+", " ", entry))
        epsg_name = resolve(f[0], consts, local)
        epsg_code = int(resolve(f[1], consts, local))
        wkt1_name = resolve(f[2], consts, local)
        proj_main = resolve(f[3], consts, local)
        proj_aux = resolve(f[4], consts, local)
        param_list = f[5]
        plist = lists.get(param_list, [])

        if (epsg_name, epsg_code) not in seen_proj:
            seen_proj.add((epsg_name, epsg_code))
            rows = []
            for pname in plist:
                en, ec, wn, unit, pn = params[pname]
                if pn is None:
                    continue  # no PROJ string equivalent
                rows.append(
                    f"        ProjParamMapping {{ epsg_name: {rs_str(en)}, epsg_code: {ec}, unit_type: UnitType::{unit}, proj_name: {rs_str(pn)} }},"
                )
            out_proj.append(
                f"    ProjMethodMapping {{ epsg_name: {rs_str(epsg_name)}, epsg_code: {epsg_code}, proj_name: {rs_str(proj_main or '')}, proj_aux: {rs_str(proj_aux or '')}, params: &[\n"
                + "\n".join(rows)
                + "\n    ] },\n"
            )
            n_proj += 1

        if wkt1_name is None:
            continue  # not representable in WKT1
        rows = []
        for pname in plist:
            en, ec, wn, unit, _ = params[pname]
            if wn is None:
                # Parameter has no WKT1 name; it cannot appear in WKT1 input.
                continue
            rows.append(
                f"        ParamMapping {{ wkt1_name: {rs_str(wn)}, epsg_name: {rs_str(en)}, epsg_code: {ec}, unit_type: UnitType::{unit} }},"
            )
        out.append(
            f"    MethodMapping {{ wkt1_name: {rs_str(wkt1_name)}, epsg_name: {rs_str(epsg_name)}, epsg_code: {epsg_code}, params: &[\n"
            + "\n".join(rows)
            + "\n    ] },\n"
        )
        n += 1
    out.append("];\n\n")
    out_proj.append("];\n")
    print(f"GDAL methods: {n}")
    print(f"PROJ methods: {n_proj}")

    # EPSG parameter code -> unit type (for ESRI entries, which lack unit info).
    code_units = {}
    for en, ec, wn, unit, _ in params.values():
        if ec == 0:
            continue  # "no code": shared by unrelated parameters
        code_units.setdefault(ec, unit)
    out.append("pub(crate) static PARAM_UNIT_TYPES: &[(i32, UnitType)] = &[\n")
    for code in sorted(code_units):
        out.append(f"    ({code}, UnitType::{code_units[code]}),\n")
    out.append("];\n\n")
    print(f"param unit types: {len(code_units)}")

    # EPSG method/parameter name-code lists from proj_constants.h, used as a
    # fuzzy fallback for WKT1 strings that carry (morphed) EPSG names instead
    # of traditional WKT1 names (how PROJ exports methods missing from its
    # WKT1 table).
    for prefix, const_name in [
        ("EPSG_NAME_METHOD_", "EPSG_METHOD_NAME_CODES"),
        ("EPSG_NAME_PARAMETER_", "EPSG_PARAM_NAME_CODES"),
    ]:
        rows = []
        for key, name in sorted(consts.items()):
            if not key.startswith(prefix):
                continue
            code = consts.get(prefix.replace("_NAME_", "_CODE_") + key[len(prefix):])
            if code is None or not code.isdigit():
                continue
            rows.append((name, int(code)))
        out.append(f"pub(crate) static {const_name}: &[(&str, i32)] = &[\n")
        for name, code in rows:
            out.append(f"    ({rs_str(name)}, {code}),\n")
        out.append("];\n\n")
        print(f"{const_name}: {len(rows)}")


def transcribe_esri(src: str, consts: dict[str, str], out: list[str]) -> None:
    param_arrays = {}
    for name, body in array_body(src, r"(?:static )?const ESRIParamMapping").items():
        rows = []
        for entry in split_entries(body):
            f = split_fields(re.sub(r"\s+", " ", entry))
            esri_name = resolve(f[0], consts, {})
            if esri_name is None:  # terminating {nullptr, ...}
                continue
            wkt2_name = resolve(f[1], consts, {})
            epsg_code = int(resolve(f[2], consts, {}) or "0")
            fixed_value = resolve(f[3], consts, {})
            is_fixed = f[4] == "true"
            rows.append((esri_name, wkt2_name, epsg_code, fixed_value, is_fixed))
        param_arrays[name] = rows

    methods_body = array_body(src, r"static const ESRIMethodMapping")["esriMappings"]
    out.append("pub(crate) static ESRI_METHODS: &[EsriMethodMapping] = &[\n")
    n = 0
    for entry in split_entries(methods_body):
        f = split_fields(re.sub(r"\s+", " ", entry))
        esri_name = resolve(f[0], consts, {})
        wkt2_name = resolve(f[1], consts, {})
        epsg_code = int(resolve(f[2], consts, {}) or "0")
        rows = []
        for en, wn, ec, fv, isf in param_arrays[f[3]]:
            wn_rs = rs_str(wn) if wn is not None else '""'
            fv_rs = rs_str(fv) if fv is not None else '""'
            rows.append(
                f"        EsriParamMapping {{ esri_name: {rs_str(en)}, epsg_name: {wn_rs}, epsg_code: {ec}, fixed_value: {fv_rs}, is_fixed_value: {str(isf).lower()} }},"
            )
        out.append(
            f"    EsriMethodMapping {{ esri_name: {rs_str(esri_name)}, epsg_name: {rs_str(wkt2_name)}, epsg_code: {epsg_code}, params: &[\n"
            + "\n".join(rows)
            + "\n    ] },\n"
        )
        n += 1
    out.append("];\n")
    print(f"ESRI methods: {n}")


def main() -> None:
    proj_root = Path(sys.argv[1])
    consts = load_constants(proj_root)
    gdal_src = strip_line_comments(
        (proj_root / "src/iso19111/operation/parammappings.cpp").read_text()
    )
    esri_src = strip_line_comments(
        (proj_root / "src/iso19111/operation/esriparammappings.cpp").read_text()
    )

    out = [
        "//! WKT1 method/parameter name mapping tables. GENERATED FILE -- DO NOT EDIT.\n",
        "//!\n",
        "//! Transcribed from PROJ (MIT License) by\n",
        "//! `generate-definitions/scripts/transcribe_proj_mappings.py` from\n",
        "//! `src/iso19111/operation/parammappings.cpp` and\n",
        "//! `src/iso19111/operation/esriparammappings.cpp`\n",
        f"//! at PROJ commit {PROJ_COMMIT}.\n",
        "//!\n",
        "//! Copyright (c) 2018, 2019, Even Rouault. See THIRD-PARTY-LICENSES.txt.\n",
        "\n",
        "use super::mappings::{EsriMethodMapping, EsriParamMapping, MethodMapping, ParamMapping, UnitType};\n",
        "\n",
    ]
    out_proj = [
        "//! EPSG method/parameter name to PROJ string name mapping table.\n",
        "//! GENERATED FILE -- DO NOT EDIT.\n",
        "//!\n",
        "//! Transcribed from PROJ (MIT License) by\n",
        "//! `generate-definitions/scripts/transcribe_proj_mappings.py` from\n",
        "//! `src/iso19111/operation/parammappings.cpp`\n",
        f"//! at PROJ commit {PROJ_COMMIT}.\n",
        "//!\n",
        "//! Copyright (c) 2018, Even Rouault. See THIRD-PARTY-LICENSES.txt.\n",
        "\n",
        "use super::mappings::{ProjMethodMapping, ProjParamMapping};\n",
        "use crate::wkt1::mappings::UnitType;\n",
        "\n",
    ]
    transcribe_gdal(gdal_src, consts, out, out_proj)
    transcribe_esri(esri_src, consts, out)

    src_dir = Path(__file__).resolve().parents[2] / "src"
    for dest, lines in [
        (src_dir / "wkt1/mappings_data.rs", out),
        (src_dir / "proj_string/mappings_data.rs", out_proj),
    ]:
        dest.write_text("".join(lines))
        print(f"wrote {dest}")
    print("now run `cargo fmt`")


if __name__ == "__main__":
    main()
