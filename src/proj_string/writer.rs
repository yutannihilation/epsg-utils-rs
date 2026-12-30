//! Writer for PROJ strings (`+proj=utm +zone=31 +datum=WGS84 ...`).
//!
//! This follows what PROJ itself writes for a CRS (`projinfo -o PROJ`), which
//! is a port of `Conversion::_exportToPROJString()`, the
//! `_exportToPROJString()` of the CRS classes, and the helpers around them.
//! The one thing written differently is the scale factor: see
//! [`ProjString::number`].
//!
//! Parts follow PROJ, Copyright (c) 2018, Even Rouault. See
//! THIRD-PARTY-LICENSES.txt.

use crate::crs::*;
use crate::error::ProjStringError;
use crate::wkt1::PRIME_MERIDIAN_DEGREES;
use crate::wkt1::mappings::UnitType;

use super::mappings::{
    DATUMS, ELLIPSOIDS, LINEAR_UNITS, PRIME_MERIDIANS, ProjMethodMapping, Shape, epsg_code,
    equivalent_name, find_method, method_code, param_code,
};

const DEG_TO_RAD: f64 = std::f64::consts::PI / 180.0;
const US_FOOT: f64 = 12.0 / 39.37;

// EPSG method codes
const TRANSVERSE_MERCATOR: i32 = 9807;
const TRANSVERSE_MERCATOR_SOUTH_ORIENTATED: i32 = 9808;
const LAMBERT_CONIC_CONFORMAL_1SP: i32 = 9801;
const MERCATOR_VARIANT_A: i32 = 9804;
const MERCATOR_VARIANT_B: i32 = 9805;
const HOTINE_OBLIQUE_MERCATOR_VARIANT_A: i32 = 9812;
const HOTINE_OBLIQUE_MERCATOR_VARIANT_B: i32 = 9815;
const KROVAK: i32 = 9819;
const KROVAK_NORTH_ORIENTATED: i32 = 1041;
const KROVAK_MODIFIED: i32 = 1042;
const KROVAK_MODIFIED_NORTH_ORIENTATED: i32 = 1043;
const POLAR_STEREOGRAPHIC_VARIANT_B: i32 = 9829;
const POPULAR_VISUALISATION_PSEUDO_MERCATOR: i32 = 1024;

// EPSG parameter codes
const COLATITUDE_OF_CONE_AXIS: i32 = 1036;
const LATITUDE_OF_NATURAL_ORIGIN: i32 = 8801;
const LONGITUDE_OF_NATURAL_ORIGIN: i32 = 8802;
const SCALE_FACTOR_AT_NATURAL_ORIGIN: i32 = 8805;
const FALSE_EASTING: i32 = 8806;
const FALSE_NORTHING: i32 = 8807;
const LATITUDE_OF_PROJECTION_CENTRE: i32 = 8811;
const LONGITUDE_OF_PROJECTION_CENTRE: i32 = 8812;
const AZIMUTH_AT_PROJECTION_CENTRE: i32 = 8813;
const ANGLE_FROM_RECTIFIED_TO_SKEW_GRID: i32 = 8814;
const SCALE_FACTOR_AT_PROJECTION_CENTRE: i32 = 8815;
const EASTING_AT_PROJECTION_CENTRE: i32 = 8816;
const NORTHING_AT_PROJECTION_CENTRE: i32 = 8817;
const LATITUDE_OF_PSEUDO_STANDARD_PARALLEL: i32 = 8818;
const LATITUDE_OF_STANDARD_PARALLEL: i32 = 8832;
const LONGITUDE_OF_ORIGIN: i32 = 8833;

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

impl Crs {
    /// Write this CRS as a PROJ string, such as
    /// `+proj=utm +zone=31 +datum=WGS84 +units=m +no_defs +type=crs`.
    ///
    /// The result is what PROJ itself writes for the CRS (`projinfo -o PROJ`),
    /// for use with software that takes PROJ strings but not WKT2 or PROJJSON,
    /// such as [proj4rs](https://crates.io/crates/proj4rs) or proj4js. The
    /// one difference is the scale factor, which is always `+k`: PROJ writes
    /// `+k_0` for some projections, which means the same to PROJ and proj4js
    /// but which proj4rs does not read.
    ///
    /// # What a PROJ string cannot say
    ///
    /// A PROJ string is a lossy description of a CRS. Prefer WKT2 or PROJJSON
    /// wherever they are accepted.
    ///
    /// - **Datum**: only the ellipsoid and the prime meridian are written,
    ///   except for WGS 84, NAD27, and NAD83 (`+datum=`). There is no
    ///   `+towgs84` or `+nadgrids`, because a CRS definition does not include
    ///   a transformation to WGS 84. Software that reads the string therefore
    ///   treats two CRSs on different datums as if they shared one, which is
    ///   wrong by up to several hundred metres (e.g. Tokyo to JGD2011).
    /// - **Axis order**: coordinates are always easting, northing or
    ///   longitude, latitude, whatever the CRS says. EPSG:4326 and the Japan
    ///   Plane Rectangular CSs, for example, are northing first. The only axes
    ///   written are the south- and west-pointing ones of Transverse Mercator
    ///   (South Orientated) and Krovak (`+axis=`).
    /// - **Angular unit**: a geographic CRS is always in degrees.
    /// - Names, identifiers, usages, and the vertical datum are dropped.
    ///
    /// # Errors
    ///
    /// - [`ProjStringError::UnsupportedCrs`] -- a vertical CRS on its own, a
    ///   derived vertical CRS, or a geodetic CRS that is neither geocentric
    ///   nor geographic.
    /// - [`ProjStringError::UnsupportedMethod`] -- the map projection has no
    ///   PROJ equivalent.
    /// - [`ProjStringError::UnsupportedParameterValue`] -- the PROJ projection
    ///   cannot take a value that the method allows.
    /// - [`ProjStringError::UnsupportedUnit`] -- a unit that the string cannot
    ///   carry where it is needed.
    ///
    /// # Example
    ///
    /// ```
    /// # #[cfg(feature = "wkt2-definitions")]
    /// # {
    /// let crs = epsg_utils::parse_wkt2(epsg_utils::epsg_to_wkt2(6678).unwrap()).unwrap();
    /// assert_eq!(
    ///     crs.to_proj_string().unwrap(),
    ///     "+proj=tmerc +lat_0=40 +lon_0=140.833333333334 +k=0.9999 +x_0=0 +y_0=0 \
    ///      +ellps=GRS80 +units=m +no_defs +type=crs",
    /// );
    /// # }
    /// ```
    pub fn to_proj_string(&self) -> Result<String, ProjStringError> {
        match self {
            Crs::ProjectedCrs(crs) => crs.to_proj_string(),
            Crs::GeogCrs(crs) => crs.to_proj_string(),
            Crs::GeodCrs(crs) => crs.to_proj_string(),
            Crs::VertCrs(_) => Err(ProjStringError::UnsupportedCrs {
                reason: "a vertical CRS on its own",
            }),
            Crs::CompoundCrs(crs) => crs.to_proj_string(),
        }
    }
}

impl ProjectedCrs {
    /// Write this CRS as a PROJ string. See [`Crs::to_proj_string`].
    pub fn to_proj_string(&self) -> Result<String, ProjStringError> {
        let mut out = ProjString::default();
        write_projected(self, &mut out)?;
        Ok(out.finish())
    }
}

impl GeogCrs {
    /// Write this CRS as a PROJ string. See [`Crs::to_proj_string`].
    pub fn to_proj_string(&self) -> Result<String, ProjStringError> {
        let mut out = ProjString::default();
        write_geographic(&self.datum, &self.coordinate_system, &mut out)?;
        Ok(out.finish())
    }
}

impl GeodCrs {
    /// Write this CRS as a PROJ string. See [`Crs::to_proj_string`].
    pub fn to_proj_string(&self) -> Result<String, ProjStringError> {
        let mut out = ProjString::default();
        write_geodetic(self, &mut out)?;
        Ok(out.finish())
    }
}

impl CompoundCrs {
    /// Write this CRS as a PROJ string. See [`Crs::to_proj_string`].
    ///
    /// The vertical component contributes its unit only (`+vunits=`).
    pub fn to_proj_string(&self) -> Result<String, ProjStringError> {
        let mut out = ProjString::default();
        for component in &self.components {
            let is_horizontal = !matches!(component, SingleCrs::VertCrs(_));
            if is_horizontal && out.has("proj") {
                return Err(ProjStringError::UnsupportedCrs {
                    reason: "a compound CRS with more than one horizontal component",
                });
            }
            match component {
                SingleCrs::ProjectedCrs(crs) => write_projected(crs, &mut out)?,
                SingleCrs::GeogCrs(crs) => {
                    write_geographic(&crs.datum, &crs.coordinate_system, &mut out)?
                }
                SingleCrs::GeodCrs(crs) => write_geodetic(crs, &mut out)?,
                SingleCrs::VertCrs(crs) => write_vertical(crs, &mut out)?,
                SingleCrs::Other(_) => {
                    return Err(ProjStringError::UnsupportedCrs {
                        reason: "a compound CRS with a component of an unsupported type",
                    });
                }
            }
        }
        if !out.has("proj") {
            return Err(ProjStringError::UnsupportedCrs {
                reason: "a compound CRS without a horizontal component",
            });
        }
        Ok(out.finish())
    }
}

// ---------------------------------------------------------------------------
// The string under construction
// ---------------------------------------------------------------------------

/// The `+key[=value]` parameters of a PROJ string, in order.
#[derive(Default)]
struct ProjString {
    params: Vec<(String, Option<String>)>,
}

impl ProjString {
    fn flag(&mut self, key: &str) {
        self.params.push((key.to_string(), None));
    }

    fn text(&mut self, key: &str, value: &str) {
        self.params.push((key.to_string(), Some(value.to_string())));
    }

    /// The scale factor is always `+k`, also where PROJ writes `+k_0`. PROJ
    /// and proj4js read either; proj4rs reads only `+k`, and takes the scale
    /// for 1 when it finds `+k_0`.
    fn number(&mut self, key: &str, value: f64) {
        let key = if key == "k_0" { "k" } else { key };
        self.params
            .push((key.to_string(), Some(format_number(value))));
    }

    fn has(&self, key: &str) -> bool {
        self.params.iter().any(|(k, _)| k == key)
    }

    fn finish(mut self) -> String {
        if !self.has("no_defs") {
            self.flag("no_defs");
        }
        if !self.has("type") {
            self.text("type", "crs");
        }
        let params: Vec<String> = self
            .params
            .into_iter()
            .map(|(key, value)| match value {
                Some(value) => format!("+{key}={value}"),
                None => format!("+{key}"),
            })
            .collect();
        params.join(" ")
    }
}

/// Format a number as C's `%.<precision>g` does.
fn format_g(value: f64, precision: usize) -> String {
    if value == 0.0 || !value.is_finite() {
        // Also turns -0 into 0.
        return if value == 0.0 {
            "0".to_string()
        } else {
            value.to_string()
        };
    }
    let scientific = format!("{:.*e}", precision - 1, value);
    let (mantissa, exponent) = scientific
        .split_once('e')
        .expect("`{:e}` writes an exponent");
    let exponent: i32 = exponent.parse().expect("`{:e}` writes a decimal exponent");
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();

    let mut out = String::new();
    if value < 0.0 {
        out.push('-');
    }
    if exponent < -4 || exponent >= precision as i32 {
        let digits = digits.trim_end_matches('0');
        out.push_str(&digits[..1]);
        if digits.len() > 1 {
            out.push('.');
            out.push_str(&digits[1..]);
        }
        out.push('e');
        out.push(if exponent < 0 { '-' } else { '+' });
        out.push_str(&format!("{:02}", exponent.abs()));
    } else if exponent < 0 {
        out.push_str("0.");
        out.push_str(&"0".repeat((-exponent - 1) as usize));
        out.push_str(digits.trim_end_matches('0'));
    } else {
        let (integer, fraction) = digits.split_at(exponent as usize + 1);
        out.push_str(integer);
        let fraction = fraction.trim_end_matches('0');
        if !fraction.is_empty() {
            out.push('.');
            out.push_str(fraction);
        }
    }
    out
}

/// Format a parameter value as PROJ does: 15 significant digits, less the
/// noise that unit conversions leave behind (55 grad is 49.5 degrees, not
/// 49.50000000000001).
pub(super) fn format_number(mut value: f64) -> String {
    let tenfold = value * 10.0;
    if (tenfold - tenfold.round()).abs() < 1e-8 {
        value = tenfold.round() / 10.0;
    }
    let formatted = format_g(value, 15);
    if formatted.contains("9999999999") {
        format_g(value, 14)
    } else {
        formatted
    }
}

// ---------------------------------------------------------------------------
// Units
// ---------------------------------------------------------------------------

/// Whether `a` and `b` are the same within PROJ's tolerance for unit factors.
fn same_factor(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-10 * a.abs()
}

/// Metres per unit; metres when the unit is absent.
fn linear_factor(unit: Option<&Unit>) -> f64 {
    match unit.and_then(|u| u.conversion_factor) {
        // Rounded in most WKT, which would show in `+to_meter=`.
        Some(factor) if same_factor(factor, US_FOOT) => US_FOOT,
        Some(factor) => factor,
        None => 1.0,
    }
}

/// Radians per unit; degrees when the unit is absent.
fn angular_factor(unit: Option<&Unit>) -> f64 {
    match unit.and_then(|u| u.conversion_factor) {
        Some(factor) if same_factor(factor, DEG_TO_RAD) => DEG_TO_RAD,
        Some(factor) => factor,
        None => DEG_TO_RAD,
    }
}

/// The plain factor of a scale unit; unity when the unit is absent.
fn scale_factor(unit: Option<&Unit>) -> f64 {
    unit.and_then(|u| u.conversion_factor).unwrap_or(1.0)
}

/// The unit of the first axis of a coordinate system.
fn first_axis_unit(cs: &CoordinateSystem) -> Option<&Unit> {
    cs.axes
        .first()
        .and_then(|axis| axis.unit.as_ref())
        .or(cs.cs_unit.as_ref())
}

fn unit_name(unit: Option<&Unit>) -> String {
    unit.map(|u| u.name.clone()).unwrap_or_default()
}

/// The name under which `+units=` knows a linear unit.
fn proj_linear_unit(factor: f64) -> Option<&'static str> {
    LINEAR_UNITS
        .iter()
        .find(|(_, metres)| (metres - factor).abs() < 1e-10 * factor)
        .map(|(id, _)| *id)
}

fn axis_points(cs: &CoordinateSystem, index: usize, direction: &str) -> bool {
    cs.axes
        .get(index)
        .is_some_and(|axis| axis.direction.eq_ignore_ascii_case(direction))
}

// ---------------------------------------------------------------------------
// Datum
// ---------------------------------------------------------------------------

/// What a PROJ string keeps of a geodetic datum.
struct DatumInfo<'a> {
    name: &'a str,
    identifiers: &'a [Identifier],
    ellipsoid: &'a Ellipsoid,
    prime_meridian: Option<&'a PrimeMeridian>,
    /// The unit of a prime meridian longitude that does not give its own.
    angle_unit: Option<&'a Unit>,
}

impl<'a> DatumInfo<'a> {
    fn new(datum: &'a Datum, angle_unit: Option<&'a Unit>) -> Result<Self, ProjStringError> {
        match datum {
            Datum::ReferenceFrame(frame) => Ok(DatumInfo {
                name: &frame.name,
                identifiers: &frame.identifiers,
                ellipsoid: &frame.ellipsoid,
                prime_meridian: frame.prime_meridian.as_ref(),
                angle_unit,
            }),
            Datum::Ensemble(ensemble) => Ok(DatumInfo {
                name: &ensemble.name,
                identifiers: &ensemble.identifiers,
                ellipsoid: ensemble
                    .ellipsoid
                    .as_ref()
                    .ok_or(ProjStringError::UnsupportedCrs {
                        reason: "a geodetic datum ensemble without an ellipsoid",
                    })?,
                prime_meridian: ensemble.prime_meridian.as_ref(),
                angle_unit,
            }),
        }
    }

    /// The semi-major axis in metres.
    fn semi_major_axis(&self) -> f64 {
        self.ellipsoid.semi_major_axis * linear_factor(self.ellipsoid.unit.as_ref())
    }

    fn is_sphere(&self) -> bool {
        self.ellipsoid.inverse_flattening == 0.0
    }

    /// The semi-minor axis in metres.
    fn semi_minor_axis(&self) -> f64 {
        let a = self.semi_major_axis();
        if self.is_sphere() {
            a
        } else {
            (1.0 - 1.0 / self.ellipsoid.inverse_flattening) * a
        }
    }

    /// The ellipsoid's name in `+ellps=`, if PROJ knows it.
    fn proj_ellipsoid(&self) -> Option<&'static str> {
        let a = self.semi_major_axis();
        ELLIPSOIDS
            .iter()
            .find(|(_, ref_a, shape)| {
                (a - ref_a).abs() < 1e-10 * ref_a
                    && match *shape {
                        Shape::SemiMinorAxis(ref_b) => {
                            (self.semi_minor_axis() - ref_b).abs() < 1e-10 * ref_b
                        }
                        Shape::InverseFlattening(ref_rf) => {
                            (self.ellipsoid.inverse_flattening - ref_rf).abs() < 1e-10 * ref_rf
                        }
                    }
            })
            .map(|(id, _, _)| *id)
    }

    /// Degrees east of Greenwich of the prime meridian.
    fn prime_meridian_degrees(&self) -> f64 {
        let Some(pm) = self.prime_meridian else {
            return 0.0;
        };
        // A longitude that matches the meridian's definition is exactly that,
        // however many digits were written.
        if let Some((_, degrees)) = PRIME_MERIDIAN_DEGREES.iter().find(|(name, degrees)| {
            equivalent_name(name, &pm.name) && (pm.irm_longitude - degrees).abs() < 1e-8
        }) {
            return *degrees;
        }
        let unit = pm.unit.as_ref().or(self.angle_unit);
        pm.irm_longitude * angular_factor(unit) / DEG_TO_RAD
    }

    /// The datum's name in `+datum=`, for the few that it can stand for.
    fn proj_datum(&self) -> Option<&'static str> {
        if self.name == "unknown" || self.prime_meridian_degrees() != 0.0 {
            return None;
        }
        // An ensemble goes by the name of the datum it replaced, and ESRI
        // prefixes datum names.
        let name = self.name.strip_suffix(" ensemble").unwrap_or(self.name);
        let name = match name.get(..2) {
            Some(prefix) if prefix.eq_ignore_ascii_case("D_") => &name[2..],
            _ => name,
        };
        let code = epsg_code(self.identifiers);
        DATUMS
            .iter()
            .find(|(_, ref_code, ref_name, ellipsoid)| {
                (code == *ref_code || equivalent_name(name, ref_name))
                    && self.proj_ellipsoid() == Some(ellipsoid)
            })
            .map(|(id, ..)| *id)
    }

    fn write_ellipsoid(&self, out: &mut ProjString) {
        if let Some(id) = self.proj_ellipsoid() {
            out.text("ellps", id);
        } else if self.is_sphere() {
            out.number("R", self.semi_major_axis());
        } else {
            out.number("a", self.semi_major_axis());
            out.number("rf", self.ellipsoid.inverse_flattening);
        }
    }

    fn write_prime_meridian(&self, out: &mut ProjString) {
        let degrees = self.prime_meridian_degrees();
        let radians = degrees * DEG_TO_RAD;
        if radians == 0.0 {
            return;
        }
        match PRIME_MERIDIANS
            .iter()
            .find(|(_, ref_degrees)| (radians - ref_degrees * DEG_TO_RAD).abs() < 1e-10)
        {
            Some((id, _)) => out.text("pm", id),
            None => out.number("pm", degrees),
        }
    }

    fn write(&self, out: &mut ProjString) {
        match self.proj_datum() {
            Some(id) => out.text("datum", id),
            None => {
                self.write_ellipsoid(out);
                self.write_prime_meridian(out);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Geographic, geodetic, and vertical CRSs
// ---------------------------------------------------------------------------

fn write_geographic(
    datum: &Datum,
    cs: &CoordinateSystem,
    out: &mut ProjString,
) -> Result<(), ProjStringError> {
    out.text("proj", "longlat");
    DatumInfo::new(datum, first_axis_unit(cs))?.write(out);
    Ok(())
}

fn write_geodetic(crs: &GeodCrs, out: &mut ProjString) -> Result<(), ProjStringError> {
    let cs = &crs.coordinate_system;
    match cs.cs_type {
        CsType::Cartesian => {
            let unit = first_axis_unit(cs);
            if !same_factor(linear_factor(unit), 1.0) {
                return Err(ProjStringError::UnsupportedUnit {
                    name: unit_name(unit),
                });
            }
            out.text("proj", "geocent");
            DatumInfo::new(&crs.datum, None)?.write(out);
            out.text("units", "m");
            Ok(())
        }
        // WKT2 allows GEODCRS for what is really a geographic CRS.
        CsType::Ellipsoidal => write_geographic(&crs.datum, cs, out),
        _ => Err(ProjStringError::UnsupportedCrs {
            reason: "a geodetic CRS that is neither geocentric nor geographic",
        }),
    }
}

fn write_vertical(crs: &VertCrs, out: &mut ProjString) -> Result<(), ProjStringError> {
    if matches!(crs.source, VertCrsSource::Derived { .. }) {
        return Err(ProjStringError::UnsupportedCrs {
            reason: "a derived vertical CRS",
        });
    }
    let factor = linear_factor(first_axis_unit(&crs.coordinate_system));
    match proj_linear_unit(factor) {
        Some(id) => out.text("vunits", id),
        None => out.number("vto_meter", factor),
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Projected CRS
// ---------------------------------------------------------------------------

/// A map projection with its method and parameters resolved to EPSG codes.
struct Conversion<'a> {
    name: &'a str,
    method_name: &'a str,
    /// 0 when the method has no EPSG code.
    method_code: i32,
    /// Each parameter with its EPSG code, or 0.
    params: Vec<(i32, &'a MapProjectionParameter)>,
}

impl<'a> Conversion<'a> {
    fn new(projection: &'a MapProjection) -> Self {
        let method = &projection.method;
        Conversion {
            name: &projection.name,
            method_name: &method.name,
            method_code: method_code(&method.name, &method.identifiers),
            params: projection
                .parameters
                .iter()
                .map(|p| (param_code(&p.name, &p.identifiers), p))
                .collect(),
        }
    }

    /// The parameter with this EPSG code.
    fn by_code(&self, code: i32) -> Option<&'a MapProjectionParameter> {
        self.params
            .iter()
            .find(|(c, _)| code != 0 && *c == code)
            .map(|(_, p)| *p)
    }

    /// The parameter with this name.
    fn by_name(&self, name: &str) -> Option<&'a MapProjectionParameter> {
        self.params
            .iter()
            .find(|(_, p)| equivalent_name(&p.name, name))
            .map(|(_, p)| *p)
    }

    /// The parameter with this EPSG code, or else this name.
    fn param(&self, name: &str, code: i32) -> Option<&'a MapProjectionParameter> {
        self.by_code(code).or_else(|| self.by_name(name))
    }

    /// The value of an angle in degrees; 0 when the parameter is absent.
    fn degrees(&self, code: i32) -> f64 {
        self.by_code(code).map_or(0.0, to_degrees)
    }

    /// The value of a length in metres; 0 when the parameter is absent.
    fn metres(&self, code: i32) -> f64 {
        self.by_code(code).map_or(0.0, to_metres)
    }

    /// The value of a scale factor, if the parameter is present.
    fn scale(&self, code: i32) -> Option<f64> {
        self.by_code(code).map(to_scale)
    }

    fn unsupported(&self) -> ProjStringError {
        ProjStringError::UnsupportedMethod {
            name: self.method_name.to_string(),
        }
    }

    fn bad_value(&self, parameter: &str, value: f64) -> ProjStringError {
        ProjStringError::UnsupportedParameterValue {
            method: self.method_name.to_string(),
            parameter: parameter.to_string(),
            value,
        }
    }

    /// The zone and hemisphere (`true` for north) if this is a UTM zone.
    fn utm_zone(&self) -> Option<(i32, bool)> {
        let mut latitude_ok = false;
        let mut scale_ok = false;
        let mut easting_ok = false;
        let mut zone = 0;
        let mut north = None;
        for (code, p) in &self.params {
            let unit = p.unit.as_ref();
            let in_degrees = same_factor(angular_factor(unit), DEG_TO_RAD);
            let in_metres = same_factor(linear_factor(unit), 1.0);
            match *code {
                LATITUDE_OF_NATURAL_ORIGIN if p.value.abs() < 1e-10 => latitude_ok = true,
                LONGITUDE_OF_NATURAL_ORIGIN | LONGITUDE_OF_ORIGIN if in_degrees => {
                    let z = (p.value + 183.0) / 6.0;
                    if z > 0.9 && z < 60.1 && (z - z.round()).abs() < 1e-10 {
                        zone = z.round() as i32;
                    }
                }
                SCALE_FACTOR_AT_NATURAL_ORIGIN
                    if same_factor(scale_factor(unit), 1.0) && (p.value - 0.9996).abs() < 1e-10 =>
                {
                    scale_ok = true
                }
                FALSE_EASTING if in_metres && p.value == 500000.0 => easting_ok = true,
                FALSE_NORTHING if in_metres => {
                    if p.value.abs() < 1e-10 {
                        north = Some(true);
                    } else if (p.value - 10000000.0).abs() < 1e-10 {
                        north = Some(false);
                    }
                }
                _ => {}
            }
        }
        match north {
            Some(north) if latitude_ok && scale_ok && easting_ok && zone > 0 => Some((zone, north)),
            _ => None,
        }
    }
}

/// The value of an angular parameter in degrees.
fn to_degrees(p: &MapProjectionParameter) -> f64 {
    p.value * angular_factor(p.unit.as_ref()) / DEG_TO_RAD
}

/// The value of a linear parameter in metres.
fn to_metres(p: &MapProjectionParameter) -> f64 {
    p.value * linear_factor(p.unit.as_ref())
}

/// The value of a scale parameter as a plain number.
fn to_scale(p: &MapProjectionParameter) -> f64 {
    p.value * scale_factor(p.unit.as_ref())
}

fn write_projected(crs: &ProjectedCrs, out: &mut ProjString) -> Result<(), ProjStringError> {
    let base = &crs.base_geodetic_crs;
    let datum = DatumInfo::new(&base.datum, base.ellipsoidal_cs_unit.as_ref())?;
    let cs = &crs.coordinate_system;
    let conversion = Conversion::new(&crs.map_projection);

    // Web mercator: a sphere's formulas on an ellipsoid's coordinates, which
    // PROJ strings spell out in a way of their own.
    if conversion.method_code == POPULAR_VISUALISATION_PSEUDO_MERCATOR
        || conversion
            .name
            .eq_ignore_ascii_case("Popular Visualisation Mercator")
    {
        return write_web_mercator(&conversion, &datum, cs, out);
    }

    write_conversion(&conversion, &datum, cs, out)?;
    datum.write(out);

    let factor = linear_factor(first_axis_unit(cs));
    if same_factor(factor, 1.0) {
        out.text("units", "m");
    } else {
        match proj_linear_unit(factor) {
            Some(id) => out.text("units", id),
            None => out.number("to_meter", factor),
        }
    }
    Ok(())
}

fn write_web_mercator(
    conversion: &Conversion,
    datum: &DatumInfo,
    cs: &CoordinateSystem,
    out: &mut ProjString,
) -> Result<(), ProjStringError> {
    let unit = first_axis_unit(cs);
    let factor = linear_factor(unit);
    let units = if same_factor(factor, 1.0) {
        "m"
    } else {
        proj_linear_unit(factor).ok_or_else(|| ProjStringError::UnsupportedUnit {
            name: unit_name(unit),
        })?
    };

    let a = datum.semi_major_axis();
    out.text("proj", "merc");
    out.number("a", a);
    out.number("b", a);
    out.number("lat_ts", 0.0);
    out.number("lon_0", conversion.degrees(LONGITUDE_OF_NATURAL_ORIGIN));
    out.number("x_0", conversion.metres(FALSE_EASTING));
    out.number("y_0", conversion.metres(FALSE_NORTHING));
    out.number("k", 1.0);
    out.text("units", units);
    out.text("nadgrids", "@null");
    out.flag("wktext");
    out.flag("no_defs");
    Ok(())
}

/// Write `+proj=` and the parameters of the projection.
fn write_conversion(
    conversion: &Conversion,
    datum: &DatumInfo,
    cs: &CoordinateSystem,
    out: &mut ProjString,
) -> Result<(), ProjStringError> {
    let mut south_west_axes = false;
    let mut negate_scale_factor = false;

    match conversion.method_code {
        TRANSVERSE_MERCATOR => {
            if let Some((zone, north)) = conversion.utm_zone() {
                out.text("proj", "utm");
                out.text("zone", &zone.to_string());
                if !north {
                    out.flag("south");
                }
                return Ok(());
            }
            // ESRI:102470 turns the axes west and south with a scale factor of
            // -1, which `+proj=tmerc` does not take.
            if conversion
                .scale(SCALE_FACTOR_AT_NATURAL_ORIGIN)
                .is_some_and(|k| k < 0.0)
                && conversion.metres(FALSE_EASTING) == 0.0
                && conversion.metres(FALSE_NORTHING) == 0.0
                && axis_points(cs, 0, "east")
                && axis_points(cs, 1, "north")
            {
                south_west_axes = true;
                negate_scale_factor = true;
            }
        }
        HOTINE_OBLIQUE_MERCATOR_VARIANT_A | HOTINE_OBLIQUE_MERCATOR_VARIANT_B => {
            // With both angles at 90 degrees this is Swiss Oblique Mercator,
            // where `+proj=omerc` is singular.
            if (conversion.degrees(AZIMUTH_AT_PROJECTION_CENTRE) - 90.0).abs() < 1e-4
                && (conversion.degrees(ANGLE_FROM_RECTIFIED_TO_SKEW_GRID) - 90.0).abs() < 1e-4
            {
                let (easting, northing) =
                    if conversion.method_code == HOTINE_OBLIQUE_MERCATOR_VARIANT_A {
                        (FALSE_EASTING, FALSE_NORTHING)
                    } else {
                        (EASTING_AT_PROJECTION_CENTRE, NORTHING_AT_PROJECTION_CENTRE)
                    };
                out.text("proj", "somerc");
                out.number("lat_0", conversion.degrees(LATITUDE_OF_PROJECTION_CENTRE));
                out.number("lon_0", conversion.degrees(LONGITUDE_OF_PROJECTION_CENTRE));
                out.number(
                    "k_0",
                    conversion
                        .scale(SCALE_FACTOR_AT_PROJECTION_CENTRE)
                        .unwrap_or(0.0),
                );
                out.number("x_0", conversion.metres(easting));
                out.number("y_0", conversion.metres(northing));
                return Ok(());
            }
        }
        KROVAK_NORTH_ORIENTATED | KROVAK_MODIFIED_NORTH_ORIENTATED => {
            // `+proj=krovak` has these two built in.
            let colatitude = conversion.degrees(COLATITUDE_OF_CONE_AXIS);
            if (colatitude - 30.2881397).abs() > 1e-7 {
                return Err(conversion.bad_value("Co-latitude of cone axis", colatitude));
            }
            let parallel = conversion.degrees(LATITUDE_OF_PSEUDO_STANDARD_PARALLEL);
            if (parallel - 78.5).abs() > 1e-8 {
                return Err(conversion.bad_value("Latitude of pseudo standard parallel", parallel));
            }
        }
        MERCATOR_VARIANT_A | MERCATOR_VARIANT_B => {
            if conversion.method_code == MERCATOR_VARIANT_B {
                // Variant B is defined by its standard parallel alone.
                let scale = conversion
                    .param("scale_factor", SCALE_FACTOR_AT_NATURAL_ORIGIN)
                    .map(to_scale);
                if let Some(scale) = scale
                    && (scale - 1.0).abs() > 1e-10
                {
                    return Err(conversion.bad_value("Scale factor at natural origin", scale));
                }
            }
            let latitude = conversion.degrees(LATITUDE_OF_NATURAL_ORIGIN);
            if latitude != 0.0 {
                return Err(conversion.bad_value("Latitude of natural origin", latitude));
            }
        }
        TRANSVERSE_MERCATOR_SOUTH_ORIENTATED => {
            // Written as `+proj=tmerc +axis=wsu`, which is the same thing only
            // without false easting and northing.
            let easting = conversion.metres(FALSE_EASTING);
            if easting != 0.0 {
                return Err(conversion.bad_value("False easting", easting));
            }
            let northing = conversion.metres(FALSE_NORTHING);
            if northing != 0.0 {
                return Err(conversion.bad_value("False northing", northing));
            }
        }
        _ => {}
    }

    // A projection that only PROJ has, which it names after its own string:
    // `METHOD["PROJ ob_tran o_proj=moll"]`, with parameters named likewise.
    if let Some(definition) = conversion.method_name.strip_prefix("PROJ ") {
        let mut tokens = definition.split(' ').filter(|token| !token.is_empty());
        let name = tokens.next().ok_or_else(|| conversion.unsupported())?;
        out.text("proj", name);
        for token in tokens {
            match token.split_once('=') {
                Some((key, value)) => out.text(key, value),
                None => out.flag(token),
            }
        }
        for (_, p) in &conversion.params {
            let value = match p.unit.as_ref().map(|unit| &unit.keyword) {
                Some(UnitKeyword::LengthUnit) => to_metres(p),
                Some(UnitKeyword::AngleUnit) => to_degrees(p),
                _ => p.value,
            };
            out.number(&p.name, value);
        }
        return Ok(());
    }

    // ESRI's name for the Spilhaus projection, scaled by the square root of 2.
    if conversion
        .method_name
        .eq_ignore_ascii_case("Adams_Square_II")
    {
        let degrees = |name| conversion.by_name(name).map_or(0.0, to_degrees);
        let metres = |name| conversion.by_name(name).map_or(0.0, to_metres);
        let scale = conversion.by_name("Scale_Factor").map_or(1.0, to_scale);
        out.text("proj", "spilhaus");
        out.number("lat_0", degrees("Latitude_Of_Center"));
        out.number("lon_0", degrees("Longitude_Of_Center"));
        out.number("azi", degrees("Azimuth"));
        out.number("k_0", std::f64::consts::SQRT_2 * scale);
        out.number("rot", degrees("XY_Plane_Rotation"));
        out.number("x_0", metres("False_Easting"));
        out.number("y_0", metres("False_Northing"));
        return Ok(());
    }

    if equivalent_name(conversion.method_name, "Peirce Quincuncial (Square)")
        || equivalent_name(conversion.method_name, "Peirce Quincuncial (Diamond)")
    {
        if let Some(scale) = conversion.scale(SCALE_FACTOR_AT_NATURAL_ORIGIN)
            && (scale - 1.0).abs() > 1e-10
        {
            return Err(conversion.bad_value("Scale factor at natural origin", scale));
        }
        if let Some(latitude) = conversion
            .by_code(LATITUDE_OF_NATURAL_ORIGIN)
            .map(to_degrees)
            && (latitude - 90.0).abs() > 1e-10
        {
            return Err(conversion.bad_value("Latitude of natural origin", latitude));
        }
    }

    let mapping = find_method(conversion.method_name, conversion.method_code)
        .filter(|mapping| !mapping.proj_name.is_empty())
        .ok_or_else(|| conversion.unsupported())?;

    out.text("proj", mapping.proj_name);
    write_aux(mapping, datum, cs, out);
    if south_west_axes {
        out.text("axis", "wsu");
    }
    if mapping.epsg_code == POLAR_STEREOGRAPHIC_VARIANT_B {
        // The pole is implied by the sign of the standard parallel.
        let parallel = conversion.degrees(LATITUDE_OF_STANDARD_PARALLEL);
        out.number("lat_0", if parallel >= 0.0 { 90.0 } else { -90.0 });
    }

    for param in mapping.params {
        let value = match conversion.param(param.epsg_name, param.epsg_code) {
            Some(p) if param.unit_type == UnitType::Angular => to_degrees(p),
            Some(p) if param.unit_type == UnitType::Linear => to_metres(p),
            Some(p) => to_scale(p),
            // `+proj=omerc` takes a missing `+gamma` for the azimuth, not 0.
            None if matches!(
                mapping.epsg_code,
                HOTINE_OBLIQUE_MERCATOR_VARIANT_A | HOTINE_OBLIQUE_MERCATOR_VARIANT_B
            ) && param.epsg_code == ANGLE_FROM_RECTIFIED_TO_SKEW_GRID =>
            {
                continue;
            }
            None if param.epsg_code == SCALE_FACTOR_AT_NATURAL_ORIGIN => 1.0,
            None => 0.0,
        };

        if mapping.epsg_code == LAMBERT_CONIC_CONFORMAL_1SP && param.proj_name == "lat_1" {
            out.number("lat_1", value);
            out.number("lat_0", value);
        } else if negate_scale_factor && param.epsg_code == SCALE_FACTOR_AT_NATURAL_ORIGIN {
            out.number(param.proj_name, -value);
        } else {
            out.number(param.proj_name, value);
        }
    }
    Ok(())
}

/// Write the flag that a method always carries, if it has one.
fn write_aux(
    mapping: &ProjMethodMapping,
    datum: &DatumInfo,
    cs: &CoordinateSystem,
    out: &mut ProjString,
) {
    let aux = mapping.proj_aux;
    if aux.is_empty() {
        return;
    }
    // Krovak's axes point south and west; `+czech` reverses both, for the
    // variant numbered westing first.
    if matches!(mapping.epsg_code, KROVAK | KROVAK_MODIFIED)
        && axis_points(cs, 0, "west")
        && axis_points(cs, 1, "south")
    {
        out.flag("czech");
        return;
    }
    // Forcing the spherical formulas is redundant on a sphere.
    if matches!(aux, "f=0" | "R_A") && datum.is_sphere() {
        return;
    }
    match aux.split_once('=') {
        Some((key, value)) => out.text(key, value),
        None => out.flag(aux),
    }
}
