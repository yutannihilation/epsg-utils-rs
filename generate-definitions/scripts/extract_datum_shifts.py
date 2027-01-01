#!/usr/bin/env python3
"""Extract the transformations to WGS 84 from PROJ's database.

Writes ../data-raw/datum_shifts.tsv, which src/bin/datum_shifts.rs converts to
the table that the crate embeds. PROJ's proj.db holds the EPSG Dataset; only
EPSG's own, non-deprecated transformations to WGS 84 that take parameters (and no
grid file) are kept. The target can be geographic (EPSG:4326) or geocentric
(EPSG:4978), which makes no difference to the parameters. Values are written as EPSG publishes them, each
with the EPSG code of its method or unit.

Usage:
  python3 extract_datum_shifts.py <path-to-proj.db>
"""

import sqlite3
import sys
from pathlib import Path

OUTPUT = Path(__file__).parent / "../data-raw/datum_shifts.tsv"

TRANSFORMATIONS = """
SELECT h.code, h.name, d.code AS datum, d.name AS datum_name,
       h.method_code AS method, h.accuracy,
       h.tx, h.ty, h.tz, h.translation_uom_code AS translation_unit,
       h.rx, h.ry, h.rz, h.rotation_uom_code AS rotation_unit,
       h.scale_difference AS scale, h.scale_difference_uom_code AS scale_unit,
       h.px, h.py, h.pz, h.pivot_uom_code AS pivot_unit
FROM helmert_transformation_table h
JOIN geodetic_crs c
  ON c.auth_name = h.source_crs_auth_name AND c.code = h.source_crs_code
JOIN geodetic_datum d
  ON d.auth_name = c.datum_auth_name AND d.code = c.datum_code
JOIN geodetic_crs t
  ON t.auth_name = h.target_crs_auth_name AND t.code = h.target_crs_code
WHERE h.auth_name = 'EPSG' AND h.deprecated = 0 AND d.auth_name = 'EPSG'
  AND t.datum_auth_name = 'EPSG' AND t.datum_code = 6326
ORDER BY d.code, h.code
"""

AREAS = """
SELECT e.name AS area, e.west_lon AS west, e.south_lat AS south,
       e.east_lon AS east, e.north_lat AS north
FROM usage u
JOIN extent e ON e.auth_name = u.extent_auth_name AND e.code = u.extent_code
WHERE u.object_table_name = 'helmert_transformation'
  AND u.object_auth_name = 'EPSG' AND u.object_code = ?
"""


def contains(outer: sqlite3.Row, inner: sqlite3.Row) -> bool:
    """Whether a box holds another. Neither may cross the antimeridian."""
    assert all(box["west"] <= box["east"] for box in (outer, inner))
    return (
        outer["west"] <= inner["west"]
        and outer["south"] <= inner["south"]
        and outer["east"] >= inner["east"]
        and outer["north"] >= inner["north"]
    )


def area_of(db: sqlite3.Connection, code: int) -> sqlite3.Row:
    """The area of a transformation. One with several usages has an area for
    each; take the one that holds the others."""
    areas = db.execute(AREAS, (code,)).fetchall()
    if len(areas) == 1:
        return areas[0]
    (area,) = (a for a in areas if all(contains(a, b) for b in areas))
    return area


def main() -> None:
    db = sqlite3.connect(f"file:{sys.argv[1]}?mode=ro", uri=True)
    db.row_factory = sqlite3.Row
    metadata = dict(tuple(row) for row in db.execute("SELECT key, value FROM metadata"))

    lines = []
    for row in db.execute(TRANSFORMATIONS).fetchall():
        fields = {**dict(row), **dict(area_of(db, row["code"]))}
        if not lines:
            lines.append("\t".join(fields))
        values = ["" if v is None else str(v) for v in fields.values()]
        assert not any("\t" in v or "\n" in v for v in values), values
        lines.append("\t".join(values))

    header = (
        f"# EPSG Dataset {metadata['EPSG.VERSION']}, from the proj.db of"
        f" PROJ {metadata['PROJ.VERSION']}. Written by"
        " scripts/extract_datum_shifts.py.\n"
    )
    OUTPUT.write_text(header + "\n".join(lines) + "\n", encoding="utf-8")
    print(f"{len(lines) - 1} transformations")


if __name__ == "__main__":
    main()
