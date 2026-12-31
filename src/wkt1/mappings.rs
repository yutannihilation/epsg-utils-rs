//! Lookup logic over the WKT1 method/parameter mapping tables.
//!
//! The tables themselves live in [`super::mappings_data`] (transcribed from
//! PROJ). This module selects the right method entry for a parsed
//! `PROJECTION` + `PARAMETER` set and maps the parameter names to their EPSG
//! equivalents.
//!
//! Parts follow PROJ, Copyright (c) 2018, Even Rouault. See
//! THIRD-PARTY-LICENSES.txt.

use crate::error::ParseError;

use super::esri_alias_data::{DATA_METHOD_NAME_CODES, DATA_PARAM_NAME_CODES};
use super::mappings_data::{
    EPSG_METHOD_NAME_CODES, EPSG_PARAM_NAME_CODES, ESRI_METHODS, PARAM_UNIT_TYPES,
    PROJECTION_METHODS,
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum UnitType {
    Angular,
    Linear,
    Scale,
    /// No unit or an unknown unit type (e.g. polynomial coefficients).
    None_,
}

pub(crate) struct ParamMapping {
    /// Empty when WKT1 has no name for the parameter.
    pub wkt1_name: &'static str,
    pub epsg_name: &'static str,
    /// 0 when the parameter has no EPSG code.
    pub epsg_code: i32,
    pub unit_type: UnitType,
    /// The key in a PROJ string. Empty when there is none.
    pub proj_name: &'static str,
}

/// A row of PROJ's projection method table, which the WKT1 reader and the
/// PROJ string writer share.
pub(crate) struct MethodMapping {
    /// Empty when WKT1 cannot express the method.
    pub wkt1_name: &'static str,
    pub epsg_name: &'static str,
    /// 0 when the method has no EPSG code.
    pub epsg_code: i32,
    /// The `+proj=` name. Empty when PROJ has no equivalent projection.
    pub proj_name: &'static str,
    /// An extra `key=value` or flag that the method always implies. Empty
    /// when there is none.
    pub proj_aux: &'static str,
    pub params: &'static [ParamMapping],
}

impl MethodMapping {
    /// The parameters that WKT1 has a name for.
    fn wkt1_params(&self) -> impl Iterator<Item = &'static ParamMapping> {
        self.params.iter().filter(|p| !p.wkt1_name.is_empty())
    }
}

pub(crate) struct EsriParamMapping {
    pub esri_name: &'static str,
    /// Empty when the parameter has no EPSG equivalent; such parameters are
    /// accepted only when their value equals `fixed_value` and are dropped.
    pub epsg_name: &'static str,
    pub epsg_code: i32,
    pub fixed_value: &'static str,
    /// Whether `fixed_value` applies when the parameter is not written.
    pub is_fixed_value: bool,
}

pub(crate) struct EsriMethodMapping {
    pub esri_name: &'static str,
    pub epsg_name: &'static str,
    pub epsg_code: i32,
    pub params: &'static [EsriParamMapping],
}

/// A parameter resolved to its EPSG name.
pub(crate) struct ResolvedParam {
    pub epsg_name: String,
    pub epsg_code: i32,
    pub unit_type: UnitType,
    pub value: f64,
}

/// A projection method resolved to its EPSG name.
pub(crate) struct ResolvedMethod {
    pub epsg_name: String,
    /// 0 when the method has no EPSG code.
    pub epsg_code: i32,
    pub params: Vec<ResolvedParam>,
}

/// Properties of the enclosing CRS that pick between method variants sharing a
/// single WKT1 name. WKT1 records only the shared name, so the variant has to
/// be inferred from the CRS around it.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct MethodContext {
    /// The base ellipsoid is a sphere (zero inverse flattening).
    pub is_sphere: bool,
    /// The coordinate system has a south- or west-pointing axis.
    pub south_west_oriented: bool,
    /// Where the CRS starts in the input, for error reporting.
    pub pos: usize,
}

impl MethodContext {
    /// Whether an EPSG method name fits this context. EPSG marks the variant
    /// in the method name itself.
    fn fits(self, epsg_name: &str) -> bool {
        !(self.south_west_oriented && epsg_name.contains("(North Orientated)"))
    }
}

/// Why a table entry could not interpret the input parameters. Kept so the
/// reported error names an actual cause instead of defaulting to a blank.
enum Reject {
    /// The entry does not define this WKT1 parameter name.
    UnknownName(String),
    /// The entry defines the name but cannot accept this value: either a
    /// fixed-value parameter set to something else, or a second spelling of an
    /// EPSG parameter the entry has already seen with a different value.
    BadValue { name: String, value: f64 },
    /// The entry needs this WKT1 parameter, which the input lacks.
    Missing(&'static str),
}

impl Reject {
    fn into_error(self, method: &str, context: MethodContext) -> ParseError {
        match self {
            Reject::UnknownName(name) => ParseError::UnknownParameter {
                method: method.to_string(),
                name,
            },
            Reject::BadValue { name, value } => ParseError::UnsupportedParameterValue {
                method: method.to_string(),
                name,
                value,
            },
            Reject::Missing(name) => ParseError::MissingWkt1Node {
                keyword: format!("PARAMETER[\"{name}\"]"),
                parent: method.to_string(),
                pos: context.pos,
            },
        }
    }
}

fn approx_eq(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-10 * a.abs().max(b.abs()).max(1.0)
}

/// Whether dropping a parameter carrying this value leaves the projection
/// unchanged: unity for a scale factor, zero for everything else.
fn is_identity_value(unit_type: UnitType, value: f64) -> bool {
    match unit_type {
        UnitType::Scale => approx_eq(value, 1.0),
        _ => approx_eq(value, 0.0),
    }
}

fn unit_type_for_code(code: i32) -> Option<UnitType> {
    PARAM_UNIT_TYPES
        .binary_search_by_key(&code, |(c, _)| *c)
        .ok()
        .map(|i| PARAM_UNIT_TYPES[i].1)
}

/// Guess a unit type from an EPSG parameter name (used when the parameter has
/// no EPSG code in the table).
fn unit_type_from_name(epsg_name: &str) -> UnitType {
    let lower = epsg_name.to_ascii_lowercase();
    let is_coefficient = {
        // Polynomial coefficients: "C1" .. "C10", "A0" .. "B3", etc.
        let mut chars = epsg_name.chars();
        matches!(chars.next(), Some('A'..='C')) && chars.all(|c| c.is_ascii_digit())
    };
    if lower.contains("latitude")
        || lower.contains("longitude")
        || lower.contains("azimuth")
        || lower.contains("angle")
        || lower.contains("rotation")
        || lower == "zone width"
    {
        UnitType::Angular
    } else if lower.contains("scale") || lower.contains("scaling") || is_coefficient {
        UnitType::Scale
    } else {
        UnitType::Linear
    }
}

/// Resolve a WKT1 `PROJECTION` name and its `PARAMETER`s to EPSG names.
///
/// Tries the GDAL table, then the ESRI table, then EPSG names directly. Within
/// a table, entries sharing a WKT1 name are filtered by the parameter set (an
/// entry matches when it defines every input parameter and every "fixed value"
/// parameter carries its expected value) and the survivors are ranked by how
/// well they fit `context`.
pub(crate) fn resolve_method(
    method_name: &str,
    input_params: &[(String, f64)],
    context: MethodContext,
) -> Result<ResolvedMethod, ParseError> {
    // A method name can appear in several tables (e.g. "Azimuthal_Equidistant"
    // is both a GDAL and an ESRI name with different parameter names), so a
    // parameter-set mismatch in one table falls through to the next. The
    // resolvers are tried lazily: each is a full table scan.
    type Resolver = fn(&str, &[(String, f64)], MethodContext) -> Option<ResolvedAttempt>;
    let rewritten = rewrite_mercator(method_name, input_params);
    let (method_name, input_params) = match &rewritten {
        Some((name, params)) => (*name, params.as_slice()),
        None => (method_name, input_params),
    };
    let mut first_err: Option<ParseError> = None;
    for resolve in [resolve_gdal as Resolver, resolve_esri, resolve_epsg_names] {
        match resolve(method_name, input_params, context) {
            Some(Ok(resolved)) => return Ok(complete(resolved, context)),
            Some(Err(e)) => {
                first_err.get_or_insert(e);
            }
            None => {}
        }
    }
    Err(
        first_err.unwrap_or_else(|| ParseError::UnknownProjectionMethod {
            name: method_name.to_string(),
        }),
    )
}

type ResolvedAttempt = Result<ResolvedMethod, ParseError>;

/// Compare two names ignoring case and every non-alphanumeric character, so
/// that `"Lambert_Conic_Conformal_(1SP)"` matches `"Lambert Conic Conformal
/// (1SP)"`. Allocation-free: both sides are compared as character streams.
pub(super) fn eq_normalized(a: &str, b: &str) -> bool {
    fn normalize(s: &str) -> impl Iterator<Item = u8> + '_ {
        s.bytes()
            .filter(u8::is_ascii_alphanumeric)
            .map(|c| c.to_ascii_lowercase())
    }
    normalize(a).eq(normalize(b))
}

/// EPSG constrains some variants to parameter values WKT1 does not enforce; a
/// candidate that contradicts its own definition is not a valid reading of the
/// input, even though its parameter *names* all matched.
fn violates_variant_domain(method: &ResolvedMethod) -> bool {
    // Polar Stereographic variant A puts the natural origin at a pole;
    // anywhere else the latitude is a standard parallel, i.e. variant B.
    if method.epsg_code == 9810
        && let Some(lat) = method
            .params
            .iter()
            .find(|p| p.epsg_name == "Latitude of natural origin")
    {
        return !approx_eq(lat.value.abs(), 90.0);
    }
    false
}

/// Choose among the entries that accepted the input: prefer ones whose own
/// EPSG definition the values satisfy, then the best contextual fit, then
/// table order.
///
/// `name_is_ambiguous` says whether the WKT1 name maps to more than one table
/// entry. When it does not, the string named its variant explicitly and is
/// taken at its word even if the values sit outside the variant's domain; when
/// it does, the domain is a real discriminator and violating every candidate
/// means the input is self-contradictory.
fn pick(
    matches: Vec<(ResolvedMethod, &'static str)>,
    context: MethodContext,
    name_is_ambiguous: bool,
) -> Option<ResolvedMethod> {
    let (in_domain, rest): (Vec<_>, Vec<_>) = matches
        .into_iter()
        .partition(|(m, _)| !violates_variant_domain(m));
    let pool = if in_domain.is_empty() && !name_is_ambiguous {
        rest
    } else {
        in_domain
    };

    let best = pool
        .iter()
        .position(|(_, epsg_name)| context.fits(epsg_name))
        .unwrap_or(0);
    pool.into_iter().nth(best).map(|(candidate, _)| candidate)
}

/// Fallback for WKT1 strings carrying (possibly morphed) EPSG names instead
/// of traditional WKT1 names: PROJ exports methods missing from its WKT1
/// table as e.g. `PROJECTION["Lambert_Conic_Conformal_(West_Orientated)"],
/// PARAMETER["Latitude of natural origin",...]`.
fn resolve_epsg_names(
    method_name: &str,
    input_params: &[(String, f64)],
    _context: MethodContext,
) -> Option<ResolvedAttempt> {
    let (epsg_name, epsg_code) = EPSG_METHOD_NAME_CODES
        .iter()
        .chain(DATA_METHOD_NAME_CODES)
        .find(|(name, _)| eq_normalized(name, method_name))?;

    let mut resolved = Vec::with_capacity(input_params.len());
    for (name, value) in input_params {
        let Some((pname, pcode)) = EPSG_PARAM_NAME_CODES
            .iter()
            .chain(DATA_PARAM_NAME_CODES)
            .find(|(pname, _)| eq_normalized(pname, name))
        else {
            return Some(Err(ParseError::UnknownParameter {
                method: method_name.to_string(),
                name: name.clone(),
            }));
        };
        resolved.push(ResolvedParam {
            epsg_name: pname.to_string(),
            epsg_code: *pcode,
            unit_type: unit_type_for_code(*pcode).unwrap_or_else(|| unit_type_from_name(pname)),
            value: *value,
        });
    }
    Some(Ok(ResolvedMethod {
        epsg_name: epsg_name.to_string(),
        epsg_code: *epsg_code,
        params: resolved,
    }))
}

const LATITUDE_OF_NATURAL_ORIGIN: i32 = 8801;
const AZIMUTH_AT_PROJECTION_CENTRE: i32 = 8813;
const ANGLE_FROM_RECTIFIED_TO_SKEW_GRID: i32 = 8814;

/// Reconcile the `latitude_of_origin` that some producers write on Mercator
/// methods, which the GDAL names do not define. PROJ does the same:
///
/// - `Mercator_1SP`: zero is redundant; anything else is really the standard
///   parallel of a `Mercator_2SP` (<https://trac.osgeo.org/gdal/ticket/3026>).
/// - `Mercator_2SP`: zero is redundant; anything else is left to be rejected.
fn rewrite_mercator(
    method_name: &str,
    input_params: &[(String, f64)],
) -> Option<(&'static str, Vec<(String, f64)>)> {
    let is_latitude = |name: &str| {
        eq_normalized(name, "latitude_of_origin")
            || eq_normalized(name, "Latitude of natural origin")
    };
    let is_1sp = eq_normalized(method_name, "Mercator_1SP");
    if !is_1sp && !eq_normalized(method_name, "Mercator_2SP") {
        return None;
    }
    let latitude = input_params.iter().find(|(n, _)| is_latitude(n))?.1;
    let others = input_params.iter().filter(|(n, _)| !is_latitude(n));

    if latitude == 0.0 {
        let name = if is_1sp {
            "Mercator_1SP"
        } else {
            "Mercator_2SP"
        };
        Some((name, others.cloned().collect()))
    } else if is_1sp {
        let mut params: Vec<_> = others
            .filter(|(n, v)| !(eq_normalized(n, "scale_factor") && *v == 1.0))
            .cloned()
            .collect();
        params.push(("standard_parallel_1".to_string(), latitude));
        Some(("Mercator_2SP", params))
    } else {
        None
    }
}

/// An EPSG method name and code.
type MethodName = (&'static str, i32);

/// Methods that EPSG splits by ellipsoid or sphere although WKT1 has one name:
/// `(ellipsoidal, spherical)`.
static SPHERICAL_VARIANTS: &[(MethodName, MethodName)] = &[
    (
        ("Equidistant Cylindrical", 1028),
        ("Equidistant Cylindrical (Spherical)", 1029),
    ),
    (
        ("Lambert Azimuthal Equal Area", 9820),
        ("Lambert Azimuthal Equal Area (Spherical)", 1027),
    ),
    (
        ("Lambert Cylindrical Equal Area", 9835),
        ("Lambert Cylindrical Equal Area (Spherical)", 9834),
    ),
];

/// Settle what the WKT1 string leaves implicit about the resolved method, so
/// that the result stands on its own as an EPSG method.
fn complete(mut resolved: ResolvedMethod, context: MethodContext) -> ResolvedMethod {
    if let Some((ellipsoidal, spherical)) = SPHERICAL_VARIANTS
        .iter()
        .find(|(e, s)| [e.1, s.1].contains(&resolved.epsg_code))
    {
        let (name, code) = if context.is_sphere {
            spherical
        } else {
            ellipsoidal
        };
        resolved.epsg_name = name.to_string();
        resolved.epsg_code = *code;
    }

    let position =
        |params: &[ResolvedParam], code: i32| params.iter().position(|p| p.epsg_code == code);
    match resolved.epsg_code {
        // At a pole, plain "Stereographic" is Polar Stereographic variant A.
        // Elsewhere it has no EPSG equivalent and keeps its own name: EPSG's
        // "Oblique Stereographic" (9809, ESRI `Double_Stereographic`) is a
        // different projection of the ellipsoid.
        0 if resolved.epsg_name == "Stereographic" => {
            if let Some(i) = position(&resolved.params, LATITUDE_OF_NATURAL_ORIGIN)
                && approx_eq(resolved.params[i].value.abs(), 90.0)
            {
                resolved.epsg_name = "Polar Stereographic (variant A)".to_string();
                resolved.epsg_code = 9810;
            }
        }
        // Mercator variant A: `Mercator_1SP` omits the latitude, always zero.
        9804 if position(&resolved.params, LATITUDE_OF_NATURAL_ORIGIN).is_none() => {
            resolved.params.insert(
                0,
                ResolvedParam {
                    epsg_name: "Latitude of natural origin".to_string(),
                    epsg_code: LATITUDE_OF_NATURAL_ORIGIN,
                    unit_type: UnitType::Angular,
                    value: 0.0,
                },
            );
        }
        // Hotine Oblique Mercator variants A and B: ESRI and older GDAL leave
        // out the angle from rectified to skew grid, meaning the azimuth.
        9812 | 9815 if position(&resolved.params, ANGLE_FROM_RECTIFIED_TO_SKEW_GRID).is_none() => {
            if let Some(i) = position(&resolved.params, AZIMUTH_AT_PROJECTION_CENTRE) {
                let value = resolved.params[i].value;
                resolved.params.insert(
                    i + 1,
                    ResolvedParam {
                        epsg_name: "Angle from Rectified to Skew Grid".to_string(),
                        epsg_code: ANGLE_FROM_RECTIFIED_TO_SKEW_GRID,
                        unit_type: UnitType::Angular,
                        value,
                    },
                );
            }
        }
        _ => {}
    }
    resolved
}

/// Popular Visualisation Pseudo Mercator with every parameter zero, i.e. the
/// conversion of EPSG:3857.
pub(crate) fn web_mercator() -> ResolvedMethod {
    let param = |epsg_name: &str, epsg_code, unit_type| ResolvedParam {
        epsg_name: epsg_name.to_string(),
        epsg_code,
        unit_type,
        value: 0.0,
    };
    ResolvedMethod {
        epsg_name: "Popular Visualisation Pseudo Mercator".to_string(),
        epsg_code: 1024,
        params: vec![
            param("Latitude of natural origin", 8801, UnitType::Angular),
            param("Longitude of natural origin", 8802, UnitType::Angular),
            param("False easting", 8806, UnitType::Linear),
            param("False northing", 8807, UnitType::Linear),
        ],
    }
}

/// Fill in the scale factor when a method that defines one omits it, since
/// readers would otherwise take it as zero, and reject the input when it lacks
/// a parameter without which the method would silently mean something else.
///
/// `params` are the `(wkt1_name, epsg_name, epsg_code)` the entry defines.
fn check_missing(
    method_code: i32,
    params: impl Iterator<Item = (&'static str, &'static str, i32)>,
    resolved: &mut Vec<ResolvedParam>,
) -> Result<(), Reject> {
    for (wkt1_name, epsg_name, epsg_code) in params {
        if resolved.iter().any(|r| r.epsg_name == epsg_name) {
            continue;
        }
        match (method_code, epsg_code) {
            // Scale factor at the natural origin, at the projection centre,
            // and on the pseudo standard parallel
            (_, 8805 | 8815 | 8819) => resolved.push(ResolvedParam {
                epsg_name: epsg_name.to_string(),
                epsg_code,
                unit_type: UnitType::Scale,
                value: 1.0,
            }),
            // Latitude of 2nd standard parallel; latitude of standard parallel
            // (Polar Stereographic variant B); latitude of natural origin of
            // Polar Stereographic variant A, which tells the poles apart
            (_, 8824 | 8832) | (9810, LATITUDE_OF_NATURAL_ORIGIN) => {
                return Err(Reject::Missing(wkt1_name));
            }
            _ => {}
        }
    }
    Ok(())
}

fn resolve_gdal(
    method_name: &str,
    input_params: &[(String, f64)],
    context: MethodContext,
) -> Option<ResolvedAttempt> {
    // The table also holds methods without a WKT1 name, for PROJ strings.
    let entries: Vec<&MethodMapping> = PROJECTION_METHODS
        .iter()
        .filter(|m| !m.wkt1_name.is_empty() && m.wkt1_name.eq_ignore_ascii_case(method_name))
        .collect();
    if entries.is_empty() {
        return None;
    }

    let mut matches = Vec::new();
    let mut reject: Option<Reject> = None;
    for candidate in &entries {
        match match_gdal(candidate, &entries, input_params) {
            Ok(params) => matches.push((
                ResolvedMethod {
                    epsg_name: candidate.epsg_name.to_string(),
                    epsg_code: candidate.epsg_code,
                    params,
                },
                candidate.epsg_name,
            )),
            Err(r) => {
                reject.get_or_insert(r);
            }
        }
    }

    match pick(matches, context, entries.len() > 1) {
        Some(resolved) => Some(Ok(resolved)),
        // The method name is known but no entry accepts this parameter set.
        None => Some(Err(reject
            .expect("a table entry exists, so it either matched or rejected")
            .into_error(method_name, context))),
    }
}

/// Match `input_params` against one GDAL table entry.
///
/// A parameter that a *sibling* variant of the same WKT1 method defines may be
/// omitted here when it carries its identity value: WKT1 producers write e.g.
/// `scale_factor` unconditionally, and Polar Stereographic variant B has no
/// scale factor, so a unity value is redundant rather than contradictory.
fn match_gdal(
    candidate: &'static MethodMapping,
    siblings: &[&'static MethodMapping],
    input_params: &[(String, f64)],
) -> Result<Vec<ResolvedParam>, Reject> {
    let find = |entry: &'static MethodMapping, name: &str| {
        entry
            .wkt1_params()
            .find(|p| p.wkt1_name.eq_ignore_ascii_case(name) || eq_normalized(p.epsg_name, name))
    };

    let mut resolved = Vec::with_capacity(input_params.len());
    for (name, value) in input_params {
        if let Some(p) = find(candidate, name) {
            resolved.push(ResolvedParam {
                epsg_name: p.epsg_name.to_string(),
                epsg_code: p.epsg_code,
                unit_type: if p.unit_type == UnitType::None_ {
                    unit_type_from_name(p.epsg_name)
                } else {
                    p.unit_type
                },
                value: *value,
            });
            continue;
        }
        match siblings.iter().find_map(|s| find(s, name)) {
            Some(p) if is_identity_value(p.unit_type, *value) => continue, // redundant
            Some(p) => {
                return Err(Reject::BadValue {
                    name: p.wkt1_name.to_string(),
                    value: *value,
                });
            }
            None => return Err(Reject::UnknownName(name.clone())),
        }
    }
    let params = candidate.wkt1_params();
    check_missing(
        candidate.epsg_code,
        params.map(|p| (p.wkt1_name, p.epsg_name, p.epsg_code)),
        &mut resolved,
    )?;
    Ok(resolved)
}

fn resolve_esri(
    method_name: &str,
    input_params: &[(String, f64)],
    context: MethodContext,
) -> Option<ResolvedAttempt> {
    let entries: Vec<&EsriMethodMapping> = ESRI_METHODS
        .iter()
        .filter(|m| m.esri_name.eq_ignore_ascii_case(method_name))
        .collect();
    if entries.is_empty() {
        return None;
    }

    let mut matches = Vec::new();
    let mut reject: Option<Reject> = None;
    for candidate in &entries {
        match match_esri(candidate, input_params) {
            Ok(params) => matches.push((
                ResolvedMethod {
                    epsg_name: candidate.epsg_name.to_string(),
                    epsg_code: candidate.epsg_code,
                    params,
                },
                candidate.epsg_name,
            )),
            Err(r) => {
                reject.get_or_insert(r);
            }
        }
    }

    match pick(matches, context, entries.len() > 1) {
        Some(resolved) => Some(Ok(resolved)),
        None => Some(Err(reject
            .expect("a table entry exists, so it either matched or rejected")
            .into_error(method_name, context))),
    }
}

/// Match `input_params` against one ESRI table entry.
fn match_esri(
    candidate: &EsriMethodMapping,
    input_params: &[(String, f64)],
) -> Result<Vec<ResolvedParam>, Reject> {
    let mut resolved: Vec<ResolvedParam> = Vec::with_capacity(input_params.len());
    for (name, value) in input_params {
        let Some(p) = candidate
            .params
            .iter()
            .find(|p| p.esri_name.eq_ignore_ascii_case(name))
        else {
            return Err(Reject::UnknownName(name.clone()));
        };
        if p.epsg_name.is_empty() {
            // No EPSG equivalent: only acceptable at its expected value. A
            // malformed table literal must fail loudly rather than default.
            let expected: f64 = p
                .fixed_value
                .parse()
                .expect("generated table holds numeric fixed values");
            if !approx_eq(*value, expected) {
                return Err(Reject::BadValue {
                    name: p.esri_name.to_string(),
                    value: *value,
                });
            }
            continue; // validated, dropped
        }
        // ESRI sometimes encodes the same EPSG parameter under two names
        // (e.g. LCC 1SP: Standard_Parallel_1 and Latitude_Of_Origin are both
        // the latitude of natural origin). Equal values collapse; differing
        // ones mean this entry is the wrong interpretation.
        if let Some(prev) = resolved.iter().find(|r| r.epsg_name == p.epsg_name) {
            if approx_eq(prev.value, *value) {
                continue;
            }
            return Err(Reject::BadValue {
                name: p.esri_name.to_string(),
                value: *value,
            });
        }
        resolved.push(ResolvedParam {
            epsg_name: p.epsg_name.to_string(),
            epsg_code: p.epsg_code,
            unit_type: unit_type_for_code(p.epsg_code)
                .unwrap_or_else(|| unit_type_from_name(p.epsg_name)),
            value: *value,
        });
    }
    for p in candidate.params {
        if p.epsg_name.is_empty() || resolved.iter().any(|r| r.epsg_name == p.epsg_name) {
            continue;
        }
        if p.is_fixed_value {
            // The method name implies this value (e.g. Behrmann is Cylindrical
            // Equal Area at 30 degrees), so it holds even when not written.
            resolved.push(ResolvedParam {
                epsg_name: p.epsg_name.to_string(),
                epsg_code: p.epsg_code,
                unit_type: unit_type_for_code(p.epsg_code)
                    .unwrap_or_else(|| unit_type_from_name(p.epsg_name)),
                value: p
                    .fixed_value
                    .parse()
                    .expect("generated table holds numeric fixed values"),
            });
        }
    }
    let params = candidate.params.iter();
    check_missing(
        candidate.epsg_code,
        params.map(|p| (p.esri_name, p.epsg_name, p.epsg_code)),
        &mut resolved,
    )?;
    Ok(resolved)
}
