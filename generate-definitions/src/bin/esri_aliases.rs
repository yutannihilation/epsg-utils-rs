//! Generate `src/wkt1/esri_alias_data.rs` from a vendored snapshot of PROJ's
//! `data/sql/esri.sql`.
//!
//! The alias tables map ESRI object names (as found in WKT1_ESRI / .prj
//! strings) to the official EPSG names used by the embedded WKT2 definitions.
//! Official names are resolved by scanning the embedded definitions
//! themselves, so no external database is needed.
//!
//! Rows are dropped (and counted) when:
//! - the EPSG code does not appear anywhere in the embedded definitions, which
//!   have no deprecated datums, or
//! - the same ESRI name maps to more than one of the other codes (ambiguous).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;

use epsg_utils::crs::*;

/// Parse `'quoted','sql','values'` from an INSERT line, handling `''` escapes.
fn parse_sql_values(line: &str) -> Option<Vec<String>> {
    let start = line.find("VALUES(")? + "VALUES(".len();
    let body = &line[start..line.rfind(')')?];
    let mut values = Vec::new();
    let mut chars = body.chars().peekable();
    loop {
        match chars.next() {
            Some('\'') => {
                let mut s = String::new();
                loop {
                    match chars.next() {
                        Some('\'') => {
                            if chars.peek() == Some(&'\'') {
                                chars.next();
                                s.push('\'');
                            } else {
                                break;
                            }
                        }
                        Some(c) => s.push(c),
                        None => return None,
                    }
                }
                values.push(s);
            }
            Some(',') | Some(' ') => {}
            None => break,
            // Non-quoted values (numbers) do not occur in alias_name rows.
            Some(_) => return None,
        }
    }
    Some(values)
}

/// The deprecated datum of GR96, and the ensemble that it is on now.
const GREENLAND_1996: i32 = 6747;
const GREENLAND_1996_ENSEMBLE: i32 = 1421;

#[derive(Default)]
struct NameMaps {
    geodetic_datum: BTreeMap<i32, String>,
    /// The semi-major axis and the inverse flattening of each geodetic datum.
    datum_ellipsoid: BTreeMap<i32, (f64, f64)>,
    vertical_datum: BTreeMap<i32, String>,
    ellipsoid: BTreeMap<i32, String>,
    unit: BTreeMap<i32, String>,
    method: BTreeMap<i32, String>,
    parameter: BTreeMap<i32, String>,
}

fn epsg_code(identifiers: &[Identifier]) -> Option<i32> {
    identifiers.iter().find_map(|id| {
        if id.authority_name == "EPSG"
            && let AuthorityId::Number(n) = id.authority_unique_id
        {
            return Some(n as i32);
        }
        None
    })
}

impl NameMaps {
    fn note_unit(&mut self, unit: &Option<Unit>) {
        if let Some(u) = unit
            && let Some(code) = epsg_code(&u.identifiers)
        {
            self.unit.entry(code).or_insert_with(|| u.name.clone());
        }
    }

    fn note_ellipsoid(&mut self, e: &Ellipsoid) {
        if let Some(code) = epsg_code(&e.identifiers) {
            self.ellipsoid.entry(code).or_insert_with(|| e.name.clone());
        }
        self.note_unit(&e.unit);
    }

    fn note_datum(&mut self, d: &Datum) {
        match d {
            Datum::ReferenceFrame(rf) => {
                if let Some(code) = epsg_code(&rf.identifiers) {
                    self.geodetic_datum
                        .entry(code)
                        .or_insert_with(|| rf.name.clone());
                    self.note_datum_ellipsoid(code, &rf.ellipsoid);
                }
                self.note_ellipsoid(&rf.ellipsoid);
            }
            Datum::Ensemble(e) => {
                if let Some(code) = epsg_code(&e.identifiers) {
                    self.geodetic_datum
                        .entry(code)
                        .or_insert_with(|| e.name.clone());
                    if let Some(el) = &e.ellipsoid {
                        self.note_datum_ellipsoid(code, el);
                    }
                }
                if let Some(el) = &e.ellipsoid {
                    self.note_ellipsoid(el);
                }
            }
        }
    }

    fn note_datum_ellipsoid(&mut self, datum: i32, e: &Ellipsoid) {
        let metres = e.unit.as_ref().and_then(|unit| unit.conversion_factor);
        let semi_major_axis = e.semi_major_axis * metres.unwrap_or(1.0);
        self.datum_ellipsoid
            .insert(datum, (semi_major_axis, e.inverse_flattening));
    }

    fn note_vertical_datum(&mut self, d: &VerticalDatum) {
        match d {
            VerticalDatum::ReferenceFrame(rf) => {
                if let Some(code) = epsg_code(&rf.identifiers) {
                    self.vertical_datum
                        .entry(code)
                        .or_insert_with(|| rf.name.clone());
                }
            }
            VerticalDatum::Ensemble(e) => {
                if let Some(code) = epsg_code(&e.identifiers) {
                    self.vertical_datum
                        .entry(code)
                        .or_insert_with(|| e.name.clone());
                }
            }
        }
    }

    fn note_cs(&mut self, cs: &CoordinateSystem) {
        self.note_unit(&cs.cs_unit);
        for axis in &cs.axes {
            self.note_unit(&axis.unit);
        }
    }

    fn note_vert_crs(&mut self, crs: &VertCrs) {
        match &crs.source {
            VertCrsSource::Datum { datum, .. } => self.note_vertical_datum(datum),
            VertCrsSource::Derived { base_vert_crs, .. } => {
                self.note_vertical_datum(&base_vert_crs.datum)
            }
        }
        self.note_cs(&crs.coordinate_system);
    }

    fn note_crs(&mut self, crs: &Crs) {
        match crs {
            Crs::ProjectedCrs(c) => {
                self.note_datum(&c.base_geodetic_crs.datum);
                self.note_unit(&c.base_geodetic_crs.ellipsoidal_cs_unit);
                self.note_cs(&c.coordinate_system);
                if let Some(code) = epsg_code(&c.map_projection.method.identifiers) {
                    self.method
                        .entry(code)
                        .or_insert_with(|| c.map_projection.method.name.clone());
                }
                for p in &c.map_projection.parameters {
                    self.note_unit(&p.unit);
                    if let Some(code) = epsg_code(&p.identifiers) {
                        self.parameter.entry(code).or_insert_with(|| p.name.clone());
                    }
                }
            }
            Crs::GeogCrs(c) => {
                self.note_datum(&c.datum);
                self.note_cs(&c.coordinate_system);
            }
            Crs::GeodCrs(c) => {
                self.note_datum(&c.datum);
                self.note_cs(&c.coordinate_system);
            }
            Crs::VertCrs(c) => self.note_vert_crs(c),
            Crs::CompoundCrs(c) => {
                for comp in &c.components {
                    match comp {
                        SingleCrs::ProjectedCrs(p) => self.note_crs(&Crs::ProjectedCrs(p.clone())),
                        SingleCrs::GeogCrs(g) => self.note_crs(&Crs::GeogCrs(g.clone())),
                        SingleCrs::GeodCrs(g) => self.note_crs(&Crs::GeodCrs(g.clone())),
                        SingleCrs::VertCrs(v) => self.note_vert_crs(v),
                        SingleCrs::Other(_) => {}
                    }
                }
            }
        }
    }
}

fn build_table(
    label: &str,
    rows: &[(String, i32)], // (esri_name, epsg_code)
    names: &BTreeMap<i32, String>,
) -> (String, usize, usize) {
    // Group by ESRI name to detect ambiguity. A code that is not embedded does
    // not make a name ambiguous: `D_South_American_1969` is both the current
    // datum and a deprecated one.
    let mut by_name: BTreeMap<&str, Vec<i32>> = BTreeMap::new();
    for (esri_name, code) in rows {
        let v = by_name.entry(esri_name.as_str()).or_default();
        if names.contains_key(code) && !v.contains(code) {
            v.push(*code);
        }
    }

    let mut out = String::new();
    let mut unresolved = 0usize;
    let mut ambiguous = 0usize;
    for (esri_name, codes) in &by_name {
        match codes.as_slice() {
            [] => unresolved += 1,
            [code] => {
                let official = &names[code];
                writeln!(out, "    ({esri_name:?}, {official:?}, {code}),").unwrap();
            }
            _ => ambiguous += 1,
        }
    }
    let kept = by_name.len() - unresolved - ambiguous;
    println!(
        "{label}: {} distinct ESRI names -> kept {kept}, dropped {unresolved} unresolved + {ambiguous} ambiguous",
        by_name.len()
    );
    (out, kept, unresolved + ambiguous)
}

/// The embedded datums with an ESRI name that also stands for a datum that is not
/// embedded, and so deprecated. Only the ellipsoid can tell which one is meant.
fn datums_with_shared_names(rows: &[(String, i32)], names: &NameMaps) -> BTreeMap<i32, (f64, f64)> {
    let is_embedded = |code: &i32| names.geodetic_datum.contains_key(code);
    rows.iter()
        .filter(|(_, code)| is_embedded(code))
        .filter(|(name, _)| (rows.iter()).any(|(other, code)| other == name && !is_embedded(code)))
        .map(|(_, code)| (*code, names.datum_ellipsoid[code]))
        .collect()
}

fn main() {
    let sql = fs::read_to_string("generate-definitions/data-raw/esri.sql")
        .expect("Failed to read generate-definitions/data-raw/esri.sql");

    let mut esri_version = String::new();
    let mut rows: BTreeMap<&'static str, Vec<(String, i32)>> = BTreeMap::new();
    for table in [
        "geodetic_datum",
        "vertical_datum",
        "ellipsoid",
        "unit_of_measure",
    ] {
        rows.insert(table, Vec::new());
    }

    for line in sql.lines() {
        if line.contains("'ESRI.VERSION'") {
            if let Some(v) = parse_sql_values(line) {
                esri_version = v.get(1).cloned().unwrap_or_default();
            }
            continue;
        }
        if !line.starts_with("INSERT INTO alias_name") {
            continue;
        }
        let Some(v) = parse_sql_values(line) else {
            continue;
        };
        // (table_name, auth_name, code, alt_name, source)
        if v.len() != 5 || v[1] != "EPSG" || v[4] != "ESRI" {
            continue;
        }
        let Ok(code) = v[2].parse::<i32>() else {
            continue;
        };
        if let Some(bucket) = rows.get_mut(v[0].as_str()) {
            bucket.push((v[3].clone(), code));
            // EPSG replaced the datum by an ensemble, as it did for WGS 84.
            // The names of the other ensembles lead to the new code already.
            if (v[0].as_str(), code) == ("geodetic_datum", GREENLAND_1996) {
                bucket.push((v[3].clone(), GREENLAND_1996_ENSEMBLE));
            }
        }
    }

    // Resolve official names from the embedded definitions.
    let mut names = NameMaps::default();
    for code in 1000..=35000 {
        let Ok(wkt) = epsg_utils::epsg_to_wkt2(code) else {
            continue;
        };
        let crs = epsg_utils::parse_wkt2(&wkt)
            .unwrap_or_else(|e| panic!("embedded WKT2 for {code} failed to parse: {e}"));
        names.note_crs(&crs);
    }
    println!(
        "resolved from embedded definitions: {} geodetic datums, {} vertical datums, {} ellipsoids, {} units",
        names.geodetic_datum.len(),
        names.vertical_datum.len(),
        names.ellipsoid.len(),
        names.unit.len()
    );

    let mut out = String::new();
    writeln!(
        out,
        "//! ESRI name alias tables. GENERATED FILE -- DO NOT EDIT.\n\
         //!\n\
         //! Generated by `cargo run -p generate-definitions --bin esri_aliases`\n\
         //! from a vendored snapshot of PROJ's `data/sql/esri.sql`\n\
         //! (PROJ master 71eb06bfa597ed1e6d673723fc509e7604fe72af, {esri_version}),\n\
         //! itself derived from ESRI's projection-engine-db-doc (Apache 2.0).\n\
         //!\n\
         //! Copyright (c) 2010-2026 Esri; Copyright (c) 2018, 2019, Even Rouault.\n\
         //! See THIRD-PARTY-LICENSES.txt.\n\
         //!\n\
         //! Each entry is `(esri_name, official_epsg_name, epsg_code)`,\n\
         //! sorted by `esri_name` for binary search.\n"
    )
    .unwrap();

    for (table, const_name) in [
        ("geodetic_datum", "GEODETIC_DATUM_ALIASES"),
        ("vertical_datum", "VERTICAL_DATUM_ALIASES"),
        ("ellipsoid", "ELLIPSOID_ALIASES"),
        ("unit_of_measure", "UNIT_ALIASES"),
    ] {
        let map = match table {
            "geodetic_datum" => &names.geodetic_datum,
            "vertical_datum" => &names.vertical_datum,
            "ellipsoid" => &names.ellipsoid,
            _ => &names.unit,
        };
        let (body, _, _) = build_table(table, &rows[table], map);
        writeln!(
            out,
            "pub(crate) static {const_name}: &[(&str, &str, i32)] = &[\n{body}];\n"
        )
        .unwrap();
    }

    let shared = datums_with_shared_names(&rows["geodetic_datum"], &names);
    println!("DATUMS_WITH_SHARED_NAMES: {} entries", shared.len());
    writeln!(
        out,
        "/// The datums in [`GEODETIC_DATUM_ALIASES`] whose ESRI name also stands for a\n\
         /// deprecated datum: the EPSG code, the semi-major axis in metres, and the\n\
         /// inverse flattening.\n\
         pub(crate) static DATUMS_WITH_SHARED_NAMES: &[(i32, f64, f64)] = &["
    )
    .unwrap();
    for (code, (semi_major_axis, inverse_flattening)) in &shared {
        writeln!(
            out,
            "    ({code}, {semi_major_axis:?}, {inverse_flattening:?}),"
        )
        .unwrap();
    }
    writeln!(out, "];\n").unwrap();

    // Method and parameter (name, code) pairs from the embedded definitions,
    // complementing the PROJ-derived name-code lists for methods that only
    // exist in PROJ's database (e.g. Lambert Conic Conformal (West
    // Orientated)).
    for (const_name, map) in [
        ("DATA_METHOD_NAME_CODES", &names.method),
        ("DATA_PARAM_NAME_CODES", &names.parameter),
    ] {
        writeln!(out, "pub(crate) static {const_name}: &[(&str, i32)] = &[").unwrap();
        for (code, name) in map {
            writeln!(out, "    ({name:?}, {code}),").unwrap();
        }
        writeln!(out, "];\n").unwrap();
        println!("{const_name}: {} entries", map.len());
    }

    fs::write("src/wkt1/esri_alias_data.rs", &out).expect("Failed to write esri_alias_data.rs");
    println!("Wrote src/wkt1/esri_alias_data.rs ({} bytes)", out.len());
}
