//! WKT1 (GDAL/ESRI dialect) parser producing [`crate::crs::Crs`].
//!
//! The two dialects share one parser; ESRI-isms (`VERTCS`, `D_` datum names,
//! `GCS_` CRS names, title-case parameter names) are absorbed per node.
//!
//! Deviations from OGC 01-009, matching GDAL/ESRI practice:
//! - `PRIMEM` longitudes are read as degrees even in a non-degree GEOGCS when
//!   they match the degree value of a known meridian (see [`primem_unit`]).
//! - Missing axes are synthesized the way PROJ does (see
//!   [`default_geographic_axes`] and [`default_projected_axes`]).
//!
//! Parts follow PROJ, Copyright (c) 2018, Even Rouault. See
//! THIRD-PARTY-LICENSES.txt.

use crate::crs::*;
use crate::error::ParseError;
use crate::wkt2::Parser;

use super::esri_alias_data as aliases;
use super::mappings::{self, MethodContext, ResolvedMethod, UnitType, eq_normalized};

/// Parse a complete WKT1 string.
pub(crate) fn parse(input: &str, lossy: bool) -> Result<Crs, ParseError> {
    let mut p = Parser::new_wkt1(input);
    p.skip_whitespace();
    let head_pos = p.pos();
    let crs = parse_crs(&mut p, lossy)?;
    p.skip_whitespace();

    // ESRI writes compound CRSs without a COMPD_CS wrapper, as a horizontal
    // CRS followed by a vertical one: `PROJCS[...],VERTCS[...]`.
    if p.peek_char() == Some(',') {
        let head = into_single_crs(crs, head_pos)?;
        let mut components = vec![head];
        while p.peek_char() == Some(',') {
            let pos = p.pos();
            let next = p.comma_then(|p| parse_crs(p, lossy))?;
            components.push(into_single_crs(next, pos)?);
            p.skip_whitespace();
        }
        if p.peek_char().is_some() {
            return Err(ParseError::TrailingInput { pos: p.pos() });
        }
        check_components(&components, head_pos)?;
        let name = components
            .iter()
            .map(single_crs_name)
            .collect::<Vec<_>>()
            .join(" + ");
        return Ok(Crs::CompoundCrs(Box::new(CompoundCrs {
            name,
            components,
            usages: vec![],
            identifiers: vec![],
            remark: None,
        })));
    }

    if p.peek_char().is_some() {
        return Err(ParseError::TrailingInput { pos: p.pos() });
    }
    Ok(crs)
}

fn single_crs_name(crs: &SingleCrs) -> &str {
    match crs {
        SingleCrs::ProjectedCrs(c) => &c.name,
        SingleCrs::GeogCrs(c) => &c.name,
        SingleCrs::GeodCrs(c) => &c.name,
        SingleCrs::VertCrs(c) => &c.name,
        SingleCrs::Other(raw) => raw,
    }
}

/// Demote a parsed CRS to a compound-CRS component. Nested compound CRSs are
/// not permitted by ISO 19111.
fn into_single_crs(crs: Crs, pos: usize) -> Result<SingleCrs, ParseError> {
    match crs {
        Crs::ProjectedCrs(c) => Ok(SingleCrs::ProjectedCrs(c)),
        Crs::GeogCrs(c) => Ok(SingleCrs::GeogCrs(c)),
        Crs::GeodCrs(c) => Ok(SingleCrs::GeodCrs(c)),
        Crs::VertCrs(c) => Ok(SingleCrs::VertCrs(c)),
        Crs::CompoundCrs(_) => Err(ParseError::UnsupportedWkt1Node {
            keyword: "COMPD_CS".to_string(),
            pos,
        }),
    }
}

fn parse_crs(p: &mut Parser, lossy: bool) -> Result<Crs, ParseError> {
    p.skip_whitespace();
    let keyword = p.peek_keyword().unwrap_or_default();
    match keyword {
        "PROJCS" => Ok(Crs::ProjectedCrs(Box::new(parse_projcs(p, lossy)?))),
        "GEOGCS" => Ok(Crs::GeogCrs(Box::new(parse_top_level_geogcs(p, lossy)?))),
        "GEOCCS" => Ok(Crs::GeodCrs(Box::new(parse_geoccs(p, lossy)?))),
        "VERT_CS" | "VERTCS" => Ok(Crs::VertCrs(Box::new(parse_vert_cs(p, lossy)?))),
        "COMPD_CS" => Ok(Crs::CompoundCrs(Box::new(parse_compd_cs(p, lossy)?))),
        "LOCAL_CS" | "FITTED_CS" | "PARAM_MT" | "CONCAT_MT" | "INVERSE_MT" | "PASSTHROUGH_MT" => {
            Err(ParseError::UnsupportedWkt1Node {
                keyword: keyword.to_string(),
                pos: p.pos(),
            })
        }
        _ => Err(ParseError::ExpectedKeyword { pos: p.pos() }),
    }
}

// ---------------------------------------------------------------------------
// Name normalization
// ---------------------------------------------------------------------------

fn underscores_to_spaces(s: &str) -> String {
    s.replace('_', " ")
}

/// EPSG names a datum ensemble `"<name> ensemble"`. For geodetic datums, WKT1
/// writes the name without the suffix (`WGS_1984`), so drop it, keeping the
/// EPSG code that records which object the input referred to. Vertical datums
/// do keep it (`VERT_DATUM["British Isles height ensemble",...]`).
pub(crate) fn strip_ensemble_suffix(name: &str) -> &str {
    name.strip_suffix(" ensemble").unwrap_or(name)
}

fn alias_lookup(table: &[(&'static str, &'static str, i32)], name: &str) -> Option<(String, i32)> {
    table
        .binary_search_by_key(&name, |(esri, _, _)| esri)
        .ok()
        .map(|i| (table[i].1.to_string(), table[i].2))
}

/// Find a unique official name whose normalized form matches `name`, comparing
/// against both the official name and its ensemble-suffix-free form.
fn normalized_scan(
    table: &[(&'static str, &'static str, i32)],
    name: &str,
) -> Option<(String, i32)> {
    let mut hit: Option<(String, i32)> = None;
    for (_, official, code) in table {
        let base = strip_ensemble_suffix(official);
        if eq_normalized(official, name) || eq_normalized(base, name) {
            match &hit {
                Some((_, prev)) if *prev != *code => return None, // ambiguous
                _ => hit = Some((official.to_string(), *code)),
            }
        }
    }
    hit
}

/// Normalize a datum-like name via an alias table, falling back to
/// underscore-to-space cleanup. Returns the name and, when the alias table
/// identified it, the EPSG code.
fn normalize_datum_name(
    table: &[(&'static str, &'static str, i32)],
    name: &str,
) -> (String, Option<i32>) {
    if let Some((official, code)) = alias_lookup(table, name) {
        return (official, Some(code));
    }
    // GDAL writes ESRI-style names without the D_ prefix (e.g. "WGS_1984").
    if let Some((official, code)) = alias_lookup(table, &format!("D_{name}")) {
        return (official, Some(code));
    }
    let stripped = name.strip_prefix("D_").unwrap_or(name);
    if let Some((official, code)) = normalized_scan(table, stripped) {
        return (official, Some(code));
    }
    (underscores_to_spaces(stripped), None)
}

/// Like [`normalize_datum_name`], for a geodetic datum. Some names also stand
/// for a deprecated datum, mostly on another ellipsoid. They are only taken for
/// the current one if `ellipsoid` is exactly that of the current one: GRS 1980
/// and WGS 84, for example, hardly differ.
fn normalize_geodetic_datum_name(name: &str, ellipsoid: &Ellipsoid) -> (String, Option<i32>) {
    let (official, code) = normalize_datum_name(aliases::GEODETIC_DATUM_ALIASES, name);
    let is_other_datum = (aliases::DATUMS_WITH_SHARED_NAMES.iter())
        .find(|(shared, _, _)| Some(*shared) == code)
        .is_some_and(|(_, semi_major_axis, inverse_flattening)| {
            (ellipsoid.semi_major_axis - semi_major_axis).abs() > 1e-3
                || (ellipsoid.inverse_flattening - inverse_flattening).abs() > 1e-7
        });
    if is_other_datum {
        let stripped = name.strip_prefix("D_").unwrap_or(name);
        return (underscores_to_spaces(stripped), None);
    }
    (official, code)
}

fn normalize_ellipsoid_name(name: &str) -> (String, Option<i32>) {
    if let Some((official, code)) = alias_lookup(aliases::ELLIPSOID_ALIASES, name) {
        return (official, Some(code));
    }
    if let Some((official, code)) = normalized_scan(aliases::ELLIPSOID_ALIASES, name) {
        return (official, Some(code));
    }
    (underscores_to_spaces(name), None)
}

/// Well-known unit spellings not covered by the ESRI alias table
/// (the table only contains linear units).
static BUILTIN_UNITS: &[(&str, &str)] = &[
    ("degree", "degree"),
    ("foot", "foot"),
    ("grad", "grad"),
    ("gradian", "grad"),
    ("kilometer", "kilometre"),
    ("kilometre", "kilometre"),
    ("link", "link"),
    ("meter", "metre"),
    ("metre", "metre"),
    ("radian", "radian"),
    ("unity", "unity"),
    ("us survey foot", "US survey foot"),
];

fn normalize_unit_name(name: &str) -> String {
    if let Some((official, _)) = alias_lookup(aliases::UNIT_ALIASES, name) {
        return official;
    }
    let lower = name.to_ascii_lowercase();
    for (from, to) in BUILTIN_UNITS {
        if lower == *from {
            return to.to_string();
        }
    }
    name.to_string()
}

/// Clean up an ESRI geographic CRS name: `GCS_WGS_1984` -> `WGS 1984`. Names
/// without the prefix are official ones, whose underscores are significant
/// (e.g. `DB_REF`).
fn normalize_geogcs_name(name: &str) -> String {
    match name.strip_prefix("GCS_") {
        Some(stripped) => underscores_to_spaces(stripped),
        None => name.to_string(),
    }
}

// ---------------------------------------------------------------------------
// Axes
// ---------------------------------------------------------------------------

/// Number axes from 1 in their WKT1 order.
fn numbered(axes: Vec<Axis>) -> Vec<Axis> {
    axes.into_iter()
        .enumerate()
        .map(|(i, mut a)| {
            a.order = Some(i as u32 + 1);
            a
        })
        .collect()
}

/// Number the explicit axes, or fall back to `defaults` when the WKT1 string
/// omitted them (OGC 01-009 leaves them optional).
fn axes_or_default(
    axes: Vec<Axis>,
    defaults: impl FnOnce() -> [Axis; 2],
    pos: usize,
) -> Result<Vec<Axis>, ParseError> {
    match axes.len() {
        0 => Ok(numbered(defaults().to_vec())),
        2 => Ok(numbered(axes)),
        _ => Err(ParseError::UnsupportedWkt1Node {
            keyword: "AXIS".to_string(),
            pos,
        }),
    }
}

/// EPSG geographic 2D CRSs whose first axis is longitude, unlike every other.
static EPSG_LON_LAT_CODES: &[f64] = &[
    7035.0, 7037.0, 7039.0, 7041.0, 7084.0, 7086.0, 7088.0, 7133.0, 8902.0, 9779.0, 9784.0,
    10307.0, 10312.0, 10673.0,
];

/// Axes of a `GEOGCS` that does not write them. An `AUTHORITY` stands for the
/// order that authority defines for the code: latitude first for all ESRI and
/// nearly all EPSG codes. Otherwise WKT1 implies longitude first. Matches PROJ
/// for codes that exist.
fn default_geographic_axes(identifiers: &[Identifier]) -> [Axis; 2] {
    let lat = Axis::new("Latitude (lat)", "north", None);
    let lon = Axis::new("Longitude (lon)", "east", None);
    let lat_first = identifiers.iter().any(|id| {
        let authority = id.authority_name.as_str();
        authority.eq_ignore_ascii_case("ESRI")
            || authority.eq_ignore_ascii_case("EPSG")
                && matches!(id.authority_unique_id,
                    AuthorityId::Number(code) if !EPSG_LON_LAT_CODES.contains(&code))
    });
    if lat_first { [lat, lon] } else { [lon, lat] }
}

/// Axes of a `PROJCS` that does not write them. Easting/northing, except for
/// the methods whose own definition points the axes elsewhere. Matches PROJ.
fn default_projected_axes(method: &ResolvedMethod, angle_unit: &Unit) -> [Axis; 2] {
    let along = |name: &str, direction: &str, meridian: f64| Axis {
        meridian: Some(Meridian {
            value: meridian,
            unit: Unit::degree(),
        }),
        ..Axis::new(name, direction, None)
    };
    let north_pole = || {
        [
            along("Easting (E)", "south", 90.0),
            along("Northing (N)", "south", 180.0),
        ]
    };
    let south_pole = || {
        [
            along("Easting (E)", "north", 90.0),
            along("Northing (N)", "north", 0.0),
        ]
    };
    let degrees = |epsg_code: i32| {
        let value = method
            .params
            .iter()
            .find(|p| p.epsg_code == epsg_code)?
            .value;
        Some(value * angle_unit.conversion_factor? / DEGREE)
    };

    match method.epsg_code {
        // Krovak
        9819 => [
            Axis::new("Southing (X)", "south", None),
            Axis::new("Westing (Y)", "west", None),
        ],
        // Transverse Mercator (South Orientated)
        9808 => [
            Axis::new("Westing (Y)", "west", None),
            Axis::new("Southing (X)", "south", None),
        ],
        // Polar Stereographic (variant A), Lambert Azimuthal Equal Area:
        // latitude of natural origin
        9810 | 9820 if degrees(8801).is_some_and(|lat| (lat - 90.0).abs() < 1e-10) => north_pole(),
        9810 | 9820 if degrees(8801).is_some_and(|lat| (lat + 90.0).abs() < 1e-10) => south_pole(),
        // Polar Stereographic (variant B): latitude of standard parallel
        9829 if degrees(8832).is_some_and(|lat| lat > 0.0) => north_pole(),
        9829 if degrees(8832).is_some_and(|lat| lat < 0.0) => south_pole(),
        _ => [
            Axis::new("Easting (E)", "east", None),
            Axis::new("Northing (N)", "north", None),
        ],
    }
}

// ---------------------------------------------------------------------------
// Shared node parsers
// ---------------------------------------------------------------------------

/// Skip a node in lossy mode; error in strict mode.
fn lossy_node(p: &mut Parser, lossy: bool, keyword: &str) -> Result<(), ParseError> {
    if lossy {
        p.skip_node()?;
        Ok(())
    } else {
        Err(ParseError::LossyWkt1Node {
            keyword: keyword.to_string(),
            pos: p.pos(),
        })
    }
}

/// Parse trailing `AUTHORITY[...]` nodes, the only trailing node WKT1 permits
/// on leaf objects.
fn trailing_authorities(p: &mut Parser) -> Result<Vec<Identifier>, ParseError> {
    let mut identifiers = Vec::new();
    p.trailing_items(|p, kw| {
        if kw == "AUTHORITY" {
            identifiers.push(parse_authority(p)?);
            Ok(())
        } else {
            Err(ParseError::UnexpectedKeyword {
                keyword: kw.to_string(),
                pos: p.pos(),
            })
        }
    })?;
    Ok(identifiers)
}

/// A `UNIT` node that this crate requires in order to produce a complete CRS.
fn require_unit(unit: Option<Unit>, parent: &str, pos: usize) -> Result<Unit, ParseError> {
    unit.ok_or_else(|| ParseError::MissingWkt1Node {
        keyword: "UNIT".to_string(),
        parent: parent.to_string(),
        pos,
    })
}

/// `AUTHORITY["EPSG","4326"]` (the code is quoted text in WKT1).
fn parse_authority(p: &mut Parser) -> Result<Identifier, ParseError> {
    let (_, id) = p.bracketed(&["AUTHORITY"], |p| {
        let authority_name = p.parse_quoted_string()?;
        let code = p.comma_then(|p| p.parse_quoted_string())?;
        // Integers only: `f64` would also accept codes such as "1E5" or "NaN".
        let authority_unique_id = match code.parse::<u32>() {
            Ok(n) => AuthorityId::Number(f64::from(n)),
            Err(_) => AuthorityId::Text(code),
        };
        Ok(Identifier {
            authority_name,
            authority_unique_id,
            version: None,
            citation: None,
            uri: None,
        })
    })?;
    Ok(id)
}

/// `UNIT["name",factor {,AUTHORITY[...]}]`. The name is normalized; the
/// conversion factor always comes from the input.
fn parse_unit(p: &mut Parser, keyword: UnitKeyword) -> Result<Unit, ParseError> {
    let (_, unit) = p.bracketed(&["UNIT"], |p| {
        let name = p.parse_quoted_string()?;
        let factor = p.comma_then(|p| p.parse_number())?;
        let identifiers = trailing_authorities(p)?;
        Ok(Unit {
            keyword,
            name: normalize_unit_name(&name),
            conversion_factor: Some(factor),
            identifiers,
        })
    })?;
    Ok(unit)
}

/// `AXIS["name",DIRECTION]` where DIRECTION is a bare keyword.
fn parse_axis(p: &mut Parser) -> Result<Axis, ParseError> {
    let pos = p.pos();
    let (_, axis) = p.bracketed(&["AXIS"], |p| {
        let name = p.parse_quoted_string()?;
        let direction = p.comma_then(|p| p.parse_identifier())?;
        let direction = match direction.to_ascii_uppercase().as_str() {
            "NORTH" => "north",
            "SOUTH" => "south",
            "EAST" => "east",
            "WEST" => "west",
            "UP" => "up",
            "DOWN" => "down",
            // "UNKNOWN" is not in OGC 01-009 but occurs in the wild.
            "OTHER" | "UNKNOWN" => "unspecified",
            _ => {
                return Err(ParseError::UnsupportedWkt1Node {
                    keyword: format!("AXIS[..., {direction}]"),
                    pos,
                });
            }
        };
        Ok(Axis::new(&name, direction, None))
    })?;
    Ok(axis)
}

/// `SPHEROID|ELLIPSOID["name",a,rf {,AUTHORITY}]`.
fn parse_spheroid(p: &mut Parser) -> Result<Ellipsoid, ParseError> {
    let (_, ellipsoid) = p.bracketed(&["SPHEROID", "ELLIPSOID"], |p| {
        let raw_name = p.parse_quoted_string()?;
        let semi_major_axis = p.comma_then(|p| p.parse_number())?;
        let inverse_flattening = p.comma_then(|p| p.parse_number())?;
        let mut identifiers = trailing_authorities(p)?;
        let (name, code) = normalize_ellipsoid_name(&raw_name);
        if identifiers.is_empty()
            && let Some(code) = code
        {
            identifiers.push(Identifier::epsg(code));
        }
        Ok(Ellipsoid {
            name,
            semi_major_axis,
            inverse_flattening,
            // WKT1 semi-major axes are always in metres, which is also the
            // WKT2 default when the unit is omitted.
            unit: None,
            identifiers,
        })
    })?;
    Ok(ellipsoid)
}

/// The meridians that PROJ knows by name, in degrees, minutes, and seconds.
static PRIME_MERIDIANS_DMS: &[(&str, f64, f64, f64)] = &[
    ("Athens", 23.0, 42.0, 58.815),
    ("Bern", 7.0, 26.0, 22.5),
    ("Bogota", -74.0, 4.0, 51.3),
    ("Brussels", 4.0, 22.0, 4.71),
    ("Ferro", -17.0, 40.0, 0.0),
    ("Jakarta", 106.0, 48.0, 27.79),
    ("Lisbon", -9.0, 7.0, 54.862),
    ("Madrid", -3.0, 41.0, 14.55),
    ("Oslo", 10.0, 43.0, 22.5),
    ("Paris RGS", 2.0, 20.0, 13.95),
    ("Rome", 12.0, 27.0, 8.4),
    ("Stockholm", 18.0, 3.0, 29.8),
];

/// Paris in degrees, as GDAL and ESRI round it.
const PARIS_DEGREES: f64 = 2.33722917;

/// The meridian of [`PRIME_MERIDIANS_DMS`] that `pm` is by its name, as its
/// longitude in decimal degrees and in sexagesimal DMS (`DD.MMSSsss`).
fn named_prime_meridian(pm: &PrimeMeridian) -> Option<(f64, f64)> {
    PRIME_MERIDIANS_DMS
        .iter()
        .find(|(name, ..)| eq_normalized(name, &pm.name))
        .map(|&(_, degrees, minutes, seconds)| {
            let sign = degrees.signum();
            let degrees = degrees.abs();
            (
                sign * (degrees + minutes / 60.0 + seconds / 3600.0),
                sign * (degrees + minutes / 100.0 + seconds / 10000.0),
            )
        })
}

/// The longitude in degrees of a meridian used by non-degree GEOGCSs, if `pm`
/// is one with its longitude written in degrees.
pub(crate) fn known_prime_meridian_degrees(pm: &PrimeMeridian) -> Option<f64> {
    let degrees = if eq_normalized("Paris", &pm.name) {
        PARIS_DEGREES
    } else {
        named_prime_meridian(pm)?.0
    };
    ((pm.irm_longitude - degrees).abs() < 1e-8).then_some(degrees)
}

/// The longitude in degrees of a meridian whose longitude is written in
/// sexagesimal DMS (`DD.MMSSsss`, EPSG:9110), as epsg.org has exported WKT2.
/// PROJ reads such a value for what it is, whatever unit it comes with.
pub(crate) fn sexagesimal_prime_meridian_degrees(pm: &PrimeMeridian) -> Option<f64> {
    let (degrees, sexagesimal) = named_prime_meridian(pm)?;
    ((pm.irm_longitude - sexagesimal).abs() < 1e-8).then_some(degrees)
}

/// The EPSG code of the geodetic datum that ESRI (`D_WGS_1984`) or GDAL
/// (`WGS_1984`) names so.
pub(crate) fn esri_geodetic_datum_code(name: &str) -> Option<i32> {
    let table = aliases::GEODETIC_DATUM_ALIASES;
    alias_lookup(table, name)
        .or_else(|| alias_lookup(table, &format!("D_{name}")))
        .map(|(_, code)| code)
}

/// The unit of a `PRIMEM` longitude. OGC 01-009 says the GEOGCS angular unit,
/// but GDAL and ESRI always write degrees. A value that matches the meridian's
/// known longitude in degrees is therefore degrees; anything else follows the
/// specification. This is PROJ's rule, applied regardless of letter case and,
/// for Paris, to units other than grads.
fn primem_unit(pm: &PrimeMeridian, angle_unit: Option<&Unit>) -> Unit {
    let is_degrees = pm.irm_longitude == 0.0 || known_prime_meridian_degrees(pm).is_some();
    match angle_unit {
        Some(unit) if !is_degrees => unit.clone(),
        _ => Unit::degree(),
    }
}

/// `PRIMEM["name",longitude {,AUTHORITY}]`. The unit is provisionally degrees;
/// a GEOGCS revises it with [`primem_unit`] once its `UNIT` is known.
fn parse_primem(p: &mut Parser) -> Result<PrimeMeridian, ParseError> {
    let (_, pm) = p.bracketed(&["PRIMEM"], |p| {
        let name = p.parse_quoted_string()?;
        let irm_longitude = p.comma_then(|p| p.parse_number())?;
        let identifiers = trailing_authorities(p)?;
        Ok(PrimeMeridian {
            name,
            irm_longitude,
            unit: Some(Unit::degree()),
            identifiers,
        })
    })?;
    Ok(pm)
}

/// `DATUM["name",SPHEROID[...] {,TOWGS84[...]} {,AUTHORITY}]`.
fn parse_datum(p: &mut Parser, lossy: bool) -> Result<GeodeticReferenceFrame, ParseError> {
    let (_, datum) = p.bracketed(&["DATUM"], |p| {
        let raw_name = p.parse_quoted_string()?;
        let ellipsoid = p.comma_then(parse_spheroid)?;
        let mut identifiers = Vec::new();
        p.trailing_items(|p, kw| match kw {
            "AUTHORITY" => {
                identifiers.push(parse_authority(p)?);
                Ok(())
            }
            "TOWGS84" | "EXTENSION" => lossy_node(p, lossy, kw),
            other => Err(ParseError::UnexpectedKeyword {
                keyword: other.to_string(),
                pos: p.pos(),
            }),
        })?;
        let (name, code) = normalize_geodetic_datum_name(&raw_name, &ellipsoid);
        let name = strip_ensemble_suffix(&name).to_string();
        if identifiers.is_empty()
            && let Some(code) = code
        {
            identifiers.push(Identifier::epsg(code));
        }
        Ok(GeodeticReferenceFrame {
            name,
            ellipsoid,
            anchor: None,
            anchor_epoch: None,
            identifiers,
            prime_meridian: None, // attached by the caller
        })
    })?;
    Ok(datum)
}

// ---------------------------------------------------------------------------
// GEOGCS
// ---------------------------------------------------------------------------

/// The parsed contents of a `GEOGCS[...]` node.
struct Geogcs {
    name: String,
    datum: GeodeticReferenceFrame,
    angle_unit: Option<Unit>,
    /// ESRI `LINUNIT`: present only for geographic 3D CRSs, giving the unit
    /// of the ellipsoidal height axis.
    linear_unit: Option<Unit>,
    axes: Vec<Axis>,
    identifiers: Vec<Identifier>,
}

fn parse_geogcs(p: &mut Parser, lossy: bool) -> Result<Geogcs, ParseError> {
    let (_, geogcs) = p.bracketed(&["GEOGCS"], |p| {
        let raw_name = p.parse_quoted_string()?;
        let mut datum = p.comma_then(|p| parse_datum(p, lossy))?;
        let mut angle_unit = None;
        let mut linear_unit = None;
        let mut axes = Vec::new();
        let mut identifiers = Vec::new();
        p.trailing_items(|p, kw| match kw {
            "PRIMEM" => {
                datum.prime_meridian = Some(parse_primem(p)?);
                Ok(())
            }
            "UNIT" => {
                angle_unit = Some(parse_unit(p, UnitKeyword::AngleUnit)?);
                Ok(())
            }
            // ESRI geographic 3D CRS: the unit of the ellipsoidal height axis.
            "LINUNIT" => {
                let (_, unit) = p.bracketed(&["LINUNIT"], |p| {
                    let name = p.parse_quoted_string()?;
                    let factor = p.comma_then(|p| p.parse_number())?;
                    Ok(Unit {
                        keyword: UnitKeyword::LengthUnit,
                        name: normalize_unit_name(&name),
                        conversion_factor: Some(factor),
                        identifiers: vec![],
                    })
                })?;
                linear_unit = Some(unit);
                Ok(())
            }
            "AXIS" => {
                axes.push(parse_axis(p)?);
                Ok(())
            }
            "AUTHORITY" => {
                identifiers.push(parse_authority(p)?);
                Ok(())
            }
            "TOWGS84" | "EXTENSION" | "METADATA" => lossy_node(p, lossy, kw),
            other => Err(ParseError::UnexpectedKeyword {
                keyword: other.to_string(),
                pos: p.pos(),
            }),
        })?;
        if let Some(pm) = &mut datum.prime_meridian {
            pm.unit = Some(primem_unit(pm, angle_unit.as_ref()));
        }
        Ok(Geogcs {
            name: normalize_geogcs_name(&raw_name),
            datum,
            angle_unit,
            linear_unit,
            axes,
            identifiers,
        })
    })?;
    Ok(geogcs)
}

fn geographic_cs(geogcs: &Geogcs, pos: usize) -> Result<CoordinateSystem, ParseError> {
    let angle_unit = require_unit(geogcs.angle_unit.clone(), "GEOGCS", pos)?;

    // An ESRI LINUNIT marks a geographic 3D CRS (ellipsoidal height axis).
    // The height axis carries LINUNIT and the angular axes carry UNIT, so all
    // three axes are unit-annotated individually rather than via `cs_unit`.
    if let Some(linear_unit) = &geogcs.linear_unit {
        let axes = match geogcs.axes.len() {
            0 => {
                let mut axes = default_geographic_axes(&geogcs.identifiers).to_vec();
                axes.push(Axis::new("Ellipsoidal height (h)", "up", None));
                axes
            }
            3 => geogcs.axes.clone(),
            _ => {
                return Err(ParseError::UnsupportedWkt1Node {
                    keyword: "AXIS".to_string(),
                    pos,
                });
            }
        };
        let axes = numbered(axes)
            .into_iter()
            .map(|mut a| {
                a.unit = Some(if a.direction == "up" || a.direction == "down" {
                    linear_unit.clone()
                } else {
                    angle_unit.clone()
                });
                a
            })
            .collect();
        return Ok(CoordinateSystem {
            cs_type: CsType::Ellipsoidal,
            dimension: 3,
            identifiers: vec![],
            axes,
            cs_unit: None,
        });
    }

    let axes = axes_or_default(
        geogcs.axes.clone(),
        || default_geographic_axes(&geogcs.identifiers),
        pos,
    )?;
    Ok(CoordinateSystem {
        cs_type: CsType::Ellipsoidal,
        dimension: 2,
        identifiers: vec![],
        axes,
        cs_unit: Some(angle_unit),
    })
}

fn parse_top_level_geogcs(p: &mut Parser, lossy: bool) -> Result<GeogCrs, ParseError> {
    let pos = p.pos();
    let geogcs = parse_geogcs(p, lossy)?;
    let coordinate_system = geographic_cs(&geogcs, pos)?;
    Ok(GeogCrs {
        name: geogcs.name,
        dynamic: None,
        datum: Datum::ReferenceFrame(geogcs.datum),
        coordinate_system,
        defining_transformations: vec![],
        usages: vec![],
        identifiers: geogcs.identifiers,
        remark: None,
    })
}

// ---------------------------------------------------------------------------
// GEOCCS
// ---------------------------------------------------------------------------

fn parse_geoccs(p: &mut Parser, lossy: bool) -> Result<GeodCrs, ParseError> {
    let start = p.pos();
    let (_, crs) = p.bracketed(&["GEOCCS"], |p| {
        let name = p.parse_quoted_string()?;
        let mut datum = p.comma_then(|p| parse_datum(p, lossy))?;
        let mut length_unit = None;
        let mut axes = Vec::new();
        let mut identifiers = Vec::new();
        p.trailing_items(|p, kw| match kw {
            "PRIMEM" => {
                datum.prime_meridian = Some(parse_primem(p)?);
                Ok(())
            }
            "UNIT" => {
                length_unit = Some(parse_unit(p, UnitKeyword::LengthUnit)?);
                Ok(())
            }
            "AXIS" => {
                axes.push(parse_axis(p)?);
                Ok(())
            }
            "AUTHORITY" => {
                identifiers.push(parse_authority(p)?);
                Ok(())
            }
            "TOWGS84" | "EXTENSION" | "METADATA" => lossy_node(p, lossy, kw),
            other => Err(ParseError::UnexpectedKeyword {
                keyword: other.to_string(),
                pos: p.pos(),
            }),
        })?;

        // OGC 01-009 axis directions for geocentric CRSs were incorrectly
        // specified (X and Y are written as OTHER), so the directions come
        // from the axis position rather than from the input.
        let geocentric = ["geocentricX", "geocentricY", "geocentricZ"];
        let names = ["Geocentric X (X)", "Geocentric Y (Y)", "Geocentric Z (Z)"];
        if !axes.is_empty() && axes.len() != 3 {
            return Err(ParseError::UnsupportedWkt1Node {
                keyword: "AXIS".to_string(),
                pos: start,
            });
        }
        let axes = (0..3)
            .map(|i| {
                let name = axes.get(i).map(|a| a.name_abbrev.clone());
                Axis::new(
                    name.as_deref().unwrap_or(names[i]),
                    geocentric[i],
                    Some(i as u32 + 1),
                )
            })
            .collect();

        Ok(GeodCrs {
            name,
            dynamic: None,
            datum: Datum::ReferenceFrame(datum),
            coordinate_system: CoordinateSystem {
                cs_type: CsType::Cartesian,
                dimension: 3,
                identifiers: vec![],
                axes,
                cs_unit: Some(require_unit(length_unit, "GEOCCS", start)?),
            },
            defining_transformations: vec![],
            usages: vec![],
            identifiers,
            remark: None,
        })
    })?;
    Ok(crs)
}

// ---------------------------------------------------------------------------
// PROJCS
// ---------------------------------------------------------------------------

/// PROJ's test for the ESRI dialect: a `GCS_` name, or neither `AXIS` nor
/// `AUTHORITY` anywhere.
fn looks_like_esri(input: &str) -> bool {
    input.contains("GEOGCS[\"GCS_") || !(input.contains("AXIS[") || input.contains("AUTHORITY["))
}

/// CRS names that mean web mercator although the `PROJECTION` says Mercator:
/// the deprecated ESRI:102113, and the output of GDAL before 1.11.
pub(crate) static WEB_MERCATOR_NAMES: &[&str] =
    &["WGS_1984_Web_Mercator", "WGS_84_Pseudo_Mercator"];

/// Whether an `EXTENSION["PROJ4",...]` node is the one GDAL attaches to
/// `Mercator_1SP` to say web mercator, which WKT1 has no name for. This is the
/// GDAL form of EPSG:3857.
fn is_web_mercator_extension(node: &str) -> bool {
    let Some(proj4) = node
        .split('"')
        .find(|s| s.trim_start().starts_with("+proj=merc"))
    else {
        return false;
    };
    let get = |key: &str| {
        proj4
            .split_whitespace()
            .filter_map(|term| term.strip_prefix('+')?.split_once('='))
            .find(|(k, _)| *k == key)
            .map(|(_, v)| v)
    };
    let is = |key: &str, expected: f64| get(key).and_then(|v| v.parse().ok()) == Some(expected);
    let is_or_absent = |key: &str, expected: f64| get(key).is_none() || is(key, expected);

    get("proj") == Some("merc")
        && get("nadgrids") == Some("@null")
        && is("a", 6378137.0)
        && is("b", 6378137.0)
        && is("lon_0", 0.0)
        && is("x_0", 0.0)
        && is("y_0", 0.0)
        && is_or_absent("lat_ts", 0.0)
        && is_or_absent("k", 1.0)
        && get("units").is_none_or(|u| u == "m")
}

fn parse_projcs(p: &mut Parser, lossy: bool) -> Result<ProjectedCrs, ParseError> {
    let start = p.pos();
    let (_, crs) = p.bracketed(&["PROJCS"], |p| {
        let name = p.parse_quoted_string()?;
        let geogcs = p.comma_then(|p| parse_geogcs(p, lossy))?;

        let mut projection_name: Option<String> = None;
        let mut raw_params: Vec<(String, f64)> = Vec::new();
        let mut length_unit: Option<Unit> = None;
        let mut axes: Vec<Axis> = Vec::new();
        let mut identifiers = Vec::new();
        // Position of an EXTENSION node that says web mercator.
        let mut web_mercator_extension: Option<usize> = None;

        p.trailing_items(|p, kw| match kw {
            "PROJECTION" => {
                let (_, name) = p.bracketed(&["PROJECTION"], |p| {
                    let name = p.parse_quoted_string()?;
                    // Any AUTHORITY is discarded: the mapping tables, not the
                    // WKT1 string, define the method identity.
                    trailing_authorities(p)?;
                    Ok(name)
                })?;
                projection_name = Some(name);
                Ok(())
            }
            "PARAMETER" => {
                let (_, pair) = p.bracketed(&["PARAMETER"], |p| {
                    let name = p.parse_quoted_string()?;
                    let value = p.comma_then(|p| p.parse_number())?;
                    trailing_authorities(p)?;
                    Ok((name, value))
                })?;
                raw_params.push(pair);
                Ok(())
            }
            "UNIT" => {
                length_unit = Some(parse_unit(p, UnitKeyword::LengthUnit)?);
                Ok(())
            }
            "AXIS" => {
                axes.push(parse_axis(p)?);
                Ok(())
            }
            "AUTHORITY" => {
                identifiers.push(parse_authority(p)?);
                Ok(())
            }
            "EXTENSION" => {
                let pos = p.pos();
                if is_web_mercator_extension(p.skip_node()?) {
                    web_mercator_extension = Some(pos);
                } else if !lossy {
                    return Err(ParseError::LossyWkt1Node {
                        keyword: kw.to_string(),
                        pos,
                    });
                }
                Ok(())
            }
            "TOWGS84" | "METADATA" => lossy_node(p, lossy, kw),
            other => Err(ParseError::UnexpectedKeyword {
                keyword: other.to_string(),
                pos: p.pos(),
            }),
        })?;

        let projection_name = projection_name.ok_or(ParseError::MissingWkt1Node {
            keyword: "PROJECTION".to_string(),
            parent: "PROJCS".to_string(),
            pos: start,
        })?;
        // WKT1 cannot express which variant of a method a CRS uses, so the
        // enclosing CRS supplies the discriminators.
        let context = MethodContext {
            is_sphere: geogcs.datum.ellipsoid.inverse_flattening == 0.0,
            south_west_oriented: if axes.is_empty() {
                // Only matters to Krovak, which ESRI points south and west
                // unless the CRS name says otherwise. Matches PROJ.
                looks_like_esri(p.input()) && !name.contains("_East_North")
            } else {
                axes.iter()
                    .any(|a| a.direction == "south" || a.direction == "west")
            },
            pos: start,
        };
        // Both spellings of web mercator only apply to a Mercator with nothing
        // shifted or scaled; otherwise they contradict the parameters.
        let is_plain_mercator = ["Mercator", "Mercator_1SP", "Mercator_2SP"]
            .iter()
            .any(|m| eq_normalized(m, &projection_name))
            && geogcs.datum.ellipsoid.semi_major_axis == 6378137.0
            && raw_params
                .iter()
                .all(|(n, v)| *v == 0.0 || (eq_normalized(n, "scale_factor") && *v == 1.0));
        let is_web_mercator = web_mercator_extension.is_some()
            || WEB_MERCATOR_NAMES.iter().any(|n| eq_normalized(n, &name));
        let resolved = if is_plain_mercator && is_web_mercator {
            mappings::web_mercator()
        } else if let Some(pos) = web_mercator_extension
            && !lossy
        {
            // It contradicts the projection, so it cannot be honored.
            return Err(ParseError::LossyWkt1Node {
                keyword: "EXTENSION".to_string(),
                pos,
            });
        } else {
            mappings::resolve_method(&projection_name, &raw_params, context)?
        };

        let angle_unit = require_unit(geogcs.angle_unit.clone(), "GEOGCS", start)?;
        let linear_unit = require_unit(length_unit, "PROJCS", start)?;
        let axes = axes_or_default(
            axes,
            || default_projected_axes(&resolved, &angle_unit),
            start,
        )?;

        let parameters = resolved
            .params
            .into_iter()
            .map(|param| {
                let unit = match param.unit_type {
                    UnitType::Angular => Some(angle_unit.clone()),
                    UnitType::Linear => Some(linear_unit.clone()),
                    UnitType::Scale | UnitType::None_ => Some(Unit::unity()),
                };
                let identifiers = if param.epsg_code != 0 {
                    vec![Identifier::epsg(param.epsg_code)]
                } else {
                    vec![]
                };
                MapProjectionParameter {
                    name: param.epsg_name,
                    value: param.value,
                    unit,
                    identifiers,
                }
            })
            .collect();

        let method_identifiers = if resolved.epsg_code != 0 {
            vec![Identifier::epsg(resolved.epsg_code)]
        } else {
            vec![]
        };

        let map_projection = MapProjection {
            name: "unnamed".to_string(),
            method: MapProjectionMethod {
                name: resolved.epsg_name,
                identifiers: method_identifiers,
            },
            parameters,
            identifiers: vec![],
        };

        Ok(ProjectedCrs {
            name,
            base_geodetic_crs: BaseGeodeticCrs {
                keyword: BaseGeodeticCrsKeyword::BaseGeogCrs,
                name: geogcs.name,
                dynamic: None,
                datum: Datum::ReferenceFrame(geogcs.datum),
                ellipsoidal_cs_unit: Some(angle_unit),
                defining_transformations: vec![],
                identifiers: geogcs.identifiers,
            },
            map_projection,
            coordinate_system: CoordinateSystem {
                cs_type: CsType::Cartesian,
                dimension: 2,
                identifiers: vec![],
                axes,
                cs_unit: Some(linear_unit),
            },
            usages: vec![],
            identifiers,
            remark: None,
        })
    })?;
    Ok(crs)
}

// ---------------------------------------------------------------------------
// VERT_CS / VERTCS
// ---------------------------------------------------------------------------

fn parse_vert_cs(p: &mut Parser, lossy: bool) -> Result<VertCrs, ParseError> {
    let start = p.pos();
    let (_, crs) = p.bracketed(&["VERT_CS", "VERTCS"], |p| {
        let name = p.parse_quoted_string()?;

        let mut datum_name: Option<String> = None;
        let mut datum_identifiers: Vec<Identifier> = Vec::new();
        let mut from_geodetic_datum = false;
        let mut unit: Option<Unit> = None;
        let mut axes: Vec<Axis> = Vec::new();
        let mut identifiers = Vec::new();
        let mut direction_param: Option<f64> = None;

        p.trailing_items(|p, kw| match kw {
            // GDAL: VERT_DATUM["name",datum-type {,AUTHORITY}]
            // ESRI: VDATUM["name"]
            "VERT_DATUM" | "VDATUM" | "VERTICALDATUM" => {
                let (_, (name, ids)) =
                    p.bracketed(&["VERT_DATUM", "VDATUM", "VERTICALDATUM"], |p| {
                        let name = p.parse_quoted_string()?;
                        let mut ids = Vec::new();
                        p.trailing_items(|p, kw| {
                            if kw == "AUTHORITY" {
                                ids.push(parse_authority(p)?);
                                Ok(())
                            } else if kw == "EXTENSION" {
                                // GDAL: EXTENSION["PROJ4_GRIDS",...]
                                lossy_node(p, lossy, kw)
                            } else if kw.is_empty() {
                                // The datum-type number (OGC 01-009); read and discard.
                                p.parse_number()?;
                                Ok(())
                            } else {
                                Err(ParseError::UnexpectedKeyword {
                                    keyword: kw.to_string(),
                                    pos: p.pos(),
                                })
                            }
                        })?;
                        Ok((name, ids))
                    })?;
                datum_name = Some(name);
                datum_identifiers = ids;
                Ok(())
            }
            // ESRI ellipsoidal-height VERTCS references a geodetic datum.
            // Its name carries over, but its identifiers must not: an EPSG
            // geodetic-datum code does not identify a vertical datum.
            "DATUM" => {
                let datum = parse_datum(p, lossy)?;
                datum_name = Some(datum.name.clone());
                from_geodetic_datum = true;
                Ok(())
            }
            "PARAMETER" => {
                let (_, (pname, value)) = p.bracketed(&["PARAMETER"], |p| {
                    let pname = p.parse_quoted_string()?;
                    let value = p.comma_then(|p| p.parse_number())?;
                    Ok((pname, value))
                })?;
                match pname.as_str() {
                    "Vertical_Shift" => {
                        if value != 0.0 && !lossy {
                            return Err(ParseError::LossyWkt1Node {
                                keyword: "PARAMETER[\"Vertical_Shift\"]".to_string(),
                                pos: p.pos(),
                            });
                        }
                        Ok(())
                    }
                    // ESRI defines only +1 (up) and -1 (down); anything else
                    // would silently invert the axis.
                    "Direction" => {
                        if value != 1.0 && value != -1.0 {
                            return Err(ParseError::UnsupportedParameterValue {
                                method: "VERTCS".to_string(),
                                name: "Direction".to_string(),
                                value,
                            });
                        }
                        direction_param = Some(value);
                        Ok(())
                    }
                    other => Err(ParseError::UnknownParameter {
                        method: "VERTCS".to_string(),
                        name: other.to_string(),
                    }),
                }
            }
            "UNIT" => {
                unit = Some(parse_unit(p, UnitKeyword::LengthUnit)?);
                Ok(())
            }
            "AXIS" => {
                axes.push(parse_axis(p)?);
                Ok(())
            }
            "AUTHORITY" => {
                identifiers.push(parse_authority(p)?);
                Ok(())
            }
            "EXTENSION" | "METADATA" => lossy_node(p, lossy, kw),
            other => Err(ParseError::UnexpectedKeyword {
                keyword: other.to_string(),
                pos: p.pos(),
            }),
        })?;

        let raw_datum_name = datum_name.ok_or(ParseError::ExpectedKeyword { pos: p.pos() })?;
        let (datum_official, datum_code) = if from_geodetic_datum {
            // Already normalized by parse_datum; no vertical-datum identity.
            (raw_datum_name, None)
        } else {
            normalize_datum_name(aliases::VERTICAL_DATUM_ALIASES, &raw_datum_name)
        };
        if datum_identifiers.is_empty()
            && let Some(code) = datum_code
        {
            datum_identifiers.push(Identifier::epsg(code));
        }

        if axes.len() > 1 {
            return Err(ParseError::UnsupportedWkt1Node {
                keyword: "AXIS".to_string(),
                pos: start,
            });
        }

        // Axis direction: explicit AXIS node (GDAL), or ESRI's
        // PARAMETER["Direction",±1], defaulting to up.
        let axis = match (axes.into_iter().next(), direction_param) {
            (Some(mut a), _) => {
                a.order = None;
                a
            }
            (None, Some(-1.0)) => Axis::new("Depth (D)", "down", None),
            // An ESRI VERTCS built on a geodetic datum measures ellipsoidal
            // height, not a gravity-related one.
            (None, _) if from_geodetic_datum => Axis::new("Ellipsoidal height (h)", "up", None),
            (None, _) => Axis::new("Gravity-related height (H)", "up", None),
        };

        Ok(VertCrs {
            name,
            source: VertCrsSource::Datum {
                dynamic: None,
                datum: VerticalDatum::ReferenceFrame(VerticalReferenceFrame {
                    name: datum_official,
                    anchor: None,
                    anchor_epoch: None,
                    identifiers: datum_identifiers,
                }),
            },
            coordinate_system: CoordinateSystem {
                cs_type: CsType::Vertical,
                dimension: 1,
                identifiers: vec![],
                axes: vec![axis],
                cs_unit: Some(require_unit(unit, "VERT_CS", start)?),
            },
            geoid_models: vec![],
            usages: vec![],
            identifiers,
            remark: None,
        })
    })?;
    Ok(crs)
}

// ---------------------------------------------------------------------------
// COMPD_CS
// ---------------------------------------------------------------------------

/// Check the shape every consumer of a compound CRS relies on: a horizontal
/// CRS followed by a vertical one.
fn check_components(components: &[SingleCrs], pos: usize) -> Result<(), ParseError> {
    match components {
        [
            SingleCrs::ProjectedCrs(_) | SingleCrs::GeogCrs(_),
            SingleCrs::VertCrs(_),
        ] => Ok(()),
        _ => Err(ParseError::UnsupportedWkt1Node {
            keyword: "COMPD_CS".to_string(),
            pos,
        }),
    }
}

fn parse_compd_cs(p: &mut Parser, lossy: bool) -> Result<CompoundCrs, ParseError> {
    let start = p.pos();
    let (_, crs) = p.bracketed(&["COMPD_CS"], |p| {
        let name = p.parse_quoted_string()?;
        let mut components = Vec::new();
        let mut identifiers = Vec::new();
        p.trailing_items(|p, kw| match kw {
            "AUTHORITY" => {
                identifiers.push(parse_authority(p)?);
                Ok(())
            }
            _ => {
                let pos = p.pos();
                let component = parse_crs(p, lossy)?;
                components.push(into_single_crs(component, pos)?);
                Ok(())
            }
        })?;
        check_components(&components, start)?;
        Ok(CompoundCrs {
            name,
            components,
            usages: vec![],
            identifiers,
            remark: None,
        })
    })?;
    Ok(crs)
}
