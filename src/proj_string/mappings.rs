//! Lookup tables for writing PROJ strings.
//!
//! The method/parameter table lives in [`super::mappings_data`] (transcribed
//! from PROJ). The small lists of names that PROJ knows by heart (ellipsoids,
//! linear units, prime meridians) are transcribed here from PROJ's
//! `src/ellps.cpp`, `src/units.cpp`, and `src/datums.cpp`.
//!
//! Parts follow PROJ, Copyright (c) 2000, Frank Warmerdam and Copyright (c)
//! 2018, Even Rouault. See THIRD-PARTY-LICENSES.txt.

use crate::crs::{AuthorityId, Identifier};
use crate::wkt1::mappings::UnitType;
use crate::wkt1::mappings_data::{EPSG_METHOD_NAME_CODES, EPSG_PARAM_NAME_CODES};

use super::mappings_data::PROJ_METHODS;

pub(crate) struct ProjParamMapping {
    pub epsg_name: &'static str,
    /// 0 when the parameter has no EPSG code.
    pub epsg_code: i32,
    pub unit_type: UnitType,
    pub proj_name: &'static str,
}

pub(crate) struct ProjMethodMapping {
    pub epsg_name: &'static str,
    /// 0 when the method has no EPSG code.
    pub epsg_code: i32,
    /// The `+proj=` name. Empty when PROJ has no equivalent projection.
    pub proj_name: &'static str,
    /// An extra `key=value` or flag that the method always implies. Empty
    /// when there is none.
    pub proj_aux: &'static str,
    pub params: &'static [ProjParamMapping],
}

/// PROJ's rule for comparing names: case, spaces, and punctuation do not
/// count, and a year may be written with or without its century (`1984` is
/// `84`).
pub(crate) fn equivalent_name(a: &str, b: &str) -> bool {
    canonical(a).eq(canonical(b))
}

/// What counts of a name in [`equivalent_name`].
fn canonical(name: &str) -> impl Iterator<Item = u8> + '_ {
    let bytes = name.as_bytes();
    let mut i = 0;
    let mut last: Option<u8> = None;
    std::iter::from_fn(move || {
        while i < bytes.len() {
            let c = bytes[i].to_ascii_lowercase();
            if matches!(
                c,
                b' ' | b'_' | b'-' | b'/' | b'(' | b')' | b'.' | b'&' | b','
            ) {
                i += 1;
                continue;
            }
            // "19dd" is "dd"
            if c == b'1'
                && last.is_some_and(|last| !last.is_ascii_digit())
                && bytes.get(i + 1) == Some(&b'9')
                && bytes.get(i + 2).is_some_and(u8::is_ascii_digit)
                && bytes.get(i + 3).is_some_and(u8::is_ascii_digit)
            {
                i += 2;
                continue;
            }
            i += 1;
            last = Some(c);
            return Some(c);
        }
        None
    })
}

/// The EPSG code among `identifiers`, or 0. A code may be written as text
/// (`ID["EPSG","9807"]`).
pub(crate) fn epsg_code(identifiers: &[Identifier]) -> i32 {
    identifiers
        .iter()
        .filter(|id| id.authority_name.eq_ignore_ascii_case("EPSG"))
        .find_map(|id| match &id.authority_unique_id {
            AuthorityId::Number(n) => Some(*n as i32),
            AuthorityId::Text(text) => text.trim().parse().ok(),
        })
        .unwrap_or(0)
}

/// The EPSG code that `identifiers` give, or else the one that `name` stands
/// for in `table`. 0 when neither tells.
fn code(table: &[(&str, i32)], name: &str, identifiers: &[Identifier]) -> i32 {
    match epsg_code(identifiers) {
        0 => table
            .iter()
            .find(|(n, _)| equivalent_name(n, name))
            .map_or(0, |(_, code)| *code),
        code => code,
    }
}

/// The EPSG code of a method, or 0.
pub(crate) fn method_code(name: &str, identifiers: &[Identifier]) -> i32 {
    code(EPSG_METHOD_NAME_CODES, name, identifiers)
}

/// The EPSG code of a parameter, or 0.
pub(crate) fn param_code(name: &str, identifiers: &[Identifier]) -> i32 {
    match code(EPSG_PARAM_NAME_CODES, name, identifiers) {
        // Two names that PROJ takes besides the EPSG ones.
        0 if equivalent_name(name, "Latitude of origin") => 8801,
        0 if equivalent_name(name, "Scale factor") => 8805,
        code => code,
    }
}

/// Parameter names that PROJ takes for one another when a parameter is found
/// neither by its code nor by its name: mostly the WKT1 names, which ESRI
/// also writes in WKT2. From PROJ's `areEquivalentParameters()`.
static EQUIVALENT_PARAMETERS: &[&[&str]] = &[
    &["latitude_of_point_1", "Latitude_Of_1st_Point"],
    &["longitude_of_point_1", "Longitude_Of_1st_Point"],
    &["latitude_of_point_2", "Latitude_Of_2nd_Point"],
    &["longitude_of_point_2", "Longitude_Of_2nd_Point"],
    &["satellite_height", "height"],
    &[
        "False easting",
        "Easting at false origin",
        "Easting at projection centre",
    ],
    &[
        "False northing",
        "Northing at false origin",
        "Northing at projection centre",
    ],
    &[
        "Scale factor at natural origin",
        "scale_factor",
        "Scale factor on initial line",
        "Scale factor at projection centre",
        "Scale factor on pseudo standard parallel",
    ],
    &[
        "latitude_of_origin",
        "latitude_of_center",
        "Latitude of natural origin",
        "Latitude of false origin",
        "Latitude of projection centre",
        "Central_Parallel",
    ],
    &[
        "central_meridian",
        "longitude_of_center",
        "Longitude of natural origin",
        "Longitude of false origin",
        "Longitude of projection centre",
        "Longitude of origin",
    ],
    &["Azimuth of initial line", "Azimuth at projection centre"],
    &["pseudo_standard_parallel_1", "standard_parallel_1"],
];

/// Whether two parameter names are in one group of [`EQUIVALENT_PARAMETERS`].
pub(crate) fn equivalent_parameters(a: &str, b: &str) -> bool {
    let has = |group: &[&str], name| group.iter().any(|n| equivalent_name(n, name));
    EQUIVALENT_PARAMETERS
        .iter()
        .any(|group| has(group, a) && has(group, b))
}

/// The table entry for a method, by EPSG code or else by name.
pub(crate) fn find_method(name: &str, code: i32) -> Option<&'static ProjMethodMapping> {
    PROJ_METHODS
        .iter()
        .find(|m| (code != 0 && m.epsg_code == code) || equivalent_name(m.epsg_name, name))
}

/// How an ellipsoid in PROJ's list gives its shape.
#[derive(Clone, Copy)]
pub(crate) enum Shape {
    InverseFlattening(f64),
    SemiMinorAxis(f64),
}

/// The ellipsoids that `+ellps=` knows: `(id, semi-major axis, shape)`.
pub(crate) static ELLIPSOIDS: &[(&str, f64, Shape)] = &[
    ("MERIT", 6378137.0, Shape::InverseFlattening(298.257)),
    ("SGS85", 6378136.0, Shape::InverseFlattening(298.257)),
    ("GRS80", 6378137.0, Shape::InverseFlattening(298.257222101)),
    ("IAU76", 6378140.0, Shape::InverseFlattening(298.257)),
    ("airy", 6377563.396, Shape::InverseFlattening(299.3249646)),
    ("APL4.9", 6378137.0, Shape::InverseFlattening(298.25)),
    ("NWL9D", 6378145.0, Shape::InverseFlattening(298.25)),
    ("mod_airy", 6377340.189, Shape::SemiMinorAxis(6356034.446)),
    ("andrae", 6377104.43, Shape::InverseFlattening(300.0)),
    ("danish", 6377019.2563, Shape::InverseFlattening(300.0)),
    ("aust_SA", 6378160.0, Shape::InverseFlattening(298.25)),
    ("GRS67", 6378160.0, Shape::InverseFlattening(298.2471674270)),
    ("GSK2011", 6378136.5, Shape::InverseFlattening(298.2564151)),
    ("bessel", 6377397.155, Shape::InverseFlattening(299.1528128)),
    (
        "bess_nam",
        6377483.865,
        Shape::InverseFlattening(299.1528128),
    ),
    ("clrk66", 6378206.4, Shape::SemiMinorAxis(6356583.8)),
    ("clrk80", 6378249.145, Shape::InverseFlattening(293.4663)),
    (
        "clrk80ign",
        6378249.2,
        Shape::InverseFlattening(293.4660212936269),
    ),
    ("CPM", 6375738.7, Shape::InverseFlattening(334.29)),
    ("delmbr", 6376428.0, Shape::InverseFlattening(311.5)),
    ("engelis", 6378136.05, Shape::InverseFlattening(298.2566)),
    ("evrst30", 6377276.345, Shape::InverseFlattening(300.8017)),
    ("evrst48", 6377304.063, Shape::InverseFlattening(300.8017)),
    ("evrst56", 6377301.243, Shape::InverseFlattening(300.8017)),
    ("evrst69", 6377295.664, Shape::InverseFlattening(300.8017)),
    ("evrstSS", 6377298.556, Shape::InverseFlattening(300.8017)),
    ("fschr60", 6378166.0, Shape::InverseFlattening(298.3)),
    ("fschr60m", 6378155.0, Shape::InverseFlattening(298.3)),
    ("fschr68", 6378150.0, Shape::InverseFlattening(298.3)),
    ("helmert", 6378200.0, Shape::InverseFlattening(298.3)),
    ("hough", 6378270.0, Shape::InverseFlattening(297.0)),
    ("intl", 6378388.0, Shape::InverseFlattening(297.0)),
    ("krass", 6378245.0, Shape::InverseFlattening(298.3)),
    ("kaula", 6378163.0, Shape::InverseFlattening(298.24)),
    ("lerch", 6378139.0, Shape::InverseFlattening(298.257)),
    ("mprts", 6397300.0, Shape::InverseFlattening(191.0)),
    ("new_intl", 6378157.5, Shape::SemiMinorAxis(6356772.2)),
    ("plessis", 6376523.0, Shape::SemiMinorAxis(6355863.0)),
    ("PZ90", 6378136.0, Shape::InverseFlattening(298.25784)),
    ("SEasia", 6378155.0, Shape::SemiMinorAxis(6356773.3205)),
    ("walbeck", 6376896.0, Shape::SemiMinorAxis(6355834.8467)),
    ("WGS60", 6378165.0, Shape::InverseFlattening(298.3)),
    ("WGS66", 6378145.0, Shape::InverseFlattening(298.25)),
    ("WGS72", 6378135.0, Shape::InverseFlattening(298.26)),
    ("WGS84", 6378137.0, Shape::InverseFlattening(298.257223563)),
    ("sphere", 6370997.0, Shape::SemiMinorAxis(6370997.0)),
];

/// The US survey foot in metres, as PROJ computes it.
pub(crate) const US_FOOT: f64 = 12.0 / 39.37;

/// The linear units that `+units=` and `+vunits=` know: `(id, metres)`.
pub(crate) static LINEAR_UNITS: &[(&str, f64)] = &[
    ("km", 1000.0),
    ("m", 1.0),
    ("dm", 0.1),
    ("cm", 0.01),
    ("mm", 0.001),
    ("kmi", 1852.0),
    ("in", 0.0254),
    ("ft", 0.3048),
    ("yd", 0.9144),
    ("mi", 1609.344),
    ("fath", 1.8288),
    ("ch", 20.1168),
    ("link", 0.201168),
    ("us-in", 100.0 / 3937.0),
    ("us-ft", US_FOOT),
    ("us-yd", 3600.0 / 3937.0),
    ("us-ch", 79200.0 / 3937.0),
    ("us-mi", 6336000.0 / 3937.0),
    ("ind-yd", 0.91439523),
    ("ind-ft", 0.30479841),
    ("ind-ch", 20.11669506),
];

const fn dms(degrees: f64, minutes: f64, seconds: f64) -> f64 {
    degrees + minutes / 60.0 + seconds / 3600.0
}

/// The prime meridians that `+pm=` knows: `(id, degrees east of Greenwich)`.
pub(crate) static PRIME_MERIDIANS: &[(&str, f64)] = &[
    ("greenwich", 0.0),
    ("lisbon", -dms(9.0, 7.0, 54.862)),
    ("paris", dms(2.0, 20.0, 14.025)),
    ("bogota", -dms(74.0, 4.0, 51.3)),
    ("madrid", -dms(3.0, 41.0, 16.58)),
    ("rome", dms(12.0, 27.0, 8.4)),
    ("bern", dms(7.0, 26.0, 22.5)),
    ("jakarta", dms(106.0, 48.0, 27.79)),
    ("ferro", -dms(17.0, 40.0, 0.0)),
    ("brussels", dms(4.0, 22.0, 4.71)),
    ("stockholm", dms(18.0, 3.0, 29.8)),
    ("athens", dms(23.0, 42.0, 58.815)),
    ("oslo", dms(10.0, 43.0, 22.5)),
    ("copenhagen", dms(12.0, 34.0, 40.35)),
];

/// The datums that `+datum=` can stand for without losing anything: `(id,
/// EPSG code, name, ellipsoid id in [`ELLIPSOIDS`])`.
pub(crate) static DATUMS: &[(&str, i32, &str, &str)] = &[
    ("WGS84", 6326, "World Geodetic System 1984", "WGS84"),
    ("NAD27", 6267, "North American Datum 1927", "clrk66"),
    ("NAD83", 6269, "North American Datum 1983", "GRS80"),
];
