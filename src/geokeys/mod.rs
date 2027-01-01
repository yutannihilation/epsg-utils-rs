//! Reader for the GeoKeys with which a GeoTIFF describes its CRS.
//!
//! This follows OGC GeoTIFF 1.1 (19-008r4). The standard names the keys but not
//! which of them a projection method takes, so that part follows libgeotiff.

use std::collections::HashSet;

use crate::crs::*;
use crate::error::ParseError;
use crate::proj_string::mappings::epsg_code;
use crate::wkt1::esri_alias_data::GEODETIC_DATUM_ALIASES;
use crate::wkt1::mappings::{MethodMapping, UnitType};
use crate::wkt1::mappings_data::PROJECTION_METHODS;
use crate::wkt1::strip_ensemble_suffix;

#[cfg(test)]
mod tests;

// The TIFF tags that hold the values of GeoKeys
const GEO_KEY_DIRECTORY_TAG: u16 = 34735;
const GEO_DOUBLE_PARAMS_TAG: u16 = 34736;
const GEO_ASCII_PARAMS_TAG: u16 = 34737;

// GeoKeys, by their names in GeoTIFF 1.0
const GT_MODEL_TYPE: u16 = 1024;
const GT_CITATION: u16 = 1026;
const GEOGRAPHIC_TYPE: u16 = 2048;
const GEOG_CITATION: u16 = 2049;
const GEOG_GEODETIC_DATUM: u16 = 2050;
const GEOG_PRIME_MERIDIAN: u16 = 2051;
const GEOG_LINEAR_UNITS: u16 = 2052;
const GEOG_ANGULAR_UNITS: u16 = 2054;
const GEOG_SEMI_MAJOR_AXIS: u16 = 2057;
const GEOG_SEMI_MINOR_AXIS: u16 = 2058;
const GEOG_INV_FLATTENING: u16 = 2059;
const GEOG_PRIME_MERIDIAN_LONG: u16 = 2061;
const PROJECTED_CS_TYPE: u16 = 3072;
const PCS_CITATION: u16 = 3073;
const PROJECTION: u16 = 3074;
const PROJ_COORD_TRANS: u16 = 3075;
const PROJ_LINEAR_UNITS: u16 = 3076;
const PROJ_LINEAR_UNIT_SIZE: u16 = 3077;
const PROJ_STD_PARALLEL_1: u16 = 3078;
const PROJ_STD_PARALLEL_2: u16 = 3079;
const PROJ_NAT_ORIGIN_LONG: u16 = 3080;
const PROJ_NAT_ORIGIN_LAT: u16 = 3081;
const PROJ_FALSE_EASTING: u16 = 3082;
const PROJ_FALSE_NORTHING: u16 = 3083;
const PROJ_FALSE_ORIGIN_LONG: u16 = 3084;
const PROJ_FALSE_ORIGIN_LAT: u16 = 3085;
const PROJ_FALSE_ORIGIN_EASTING: u16 = 3086;
const PROJ_FALSE_ORIGIN_NORTHING: u16 = 3087;
const PROJ_CENTER_LONG: u16 = 3088;
const PROJ_CENTER_LAT: u16 = 3089;
const PROJ_CENTER_EASTING: u16 = 3090;
const PROJ_CENTER_NORTHING: u16 = 3091;
const PROJ_SCALE_AT_NAT_ORIGIN: u16 = 3092;
const PROJ_SCALE_AT_CENTER: u16 = 3093;
const PROJ_STRAIGHT_VERT_POLE_LONG: u16 = 3095;

/// The value of a key that is there but says nothing.
const UNDEFINED: u16 = 0;
/// The value of a key whose object has no EPSG code, and is described by other
/// keys instead.
const USER_DEFINED: u16 = 32767;

const MODEL_TYPE_PROJECTED: u16 = 1;
const MODEL_TYPE_GEOGRAPHIC: u16 = 2;

// EPSG codes
const GREENWICH: u16 = 8901;
const METRE: u16 = 9001;
const FOOT: u16 = 9002;
const US_SURVEY_FOOT: u16 = 9003;
const DEGREE: u16 = 9102;

/// How far two longitudes of a prime meridian can be apart and still be the
/// same, in degrees or grads. Files round them to about 7 decimals.
const LONGITUDE_TOLERANCE: f64 = 1e-6;
/// How far two axes of an ellipsoid can be apart and still be the same, in
/// metres. Files round the axes to centimetres, or the inverse flattening to
/// three decimals, which moves the semi-minor axis by 2 cm. This does not tell
/// apart ellipsoids that are closer, such as most variants of Clarke 1880.
const AXIS_TOLERANCE: f64 = 0.1;

pub(crate) fn parse(directory: &[u16], doubles: &[f64], ascii: &str) -> Result<Crs, ParseError> {
    let keys = GeoKeys::new(directory, doubles, ascii)?;
    let model_type = keys.code(GT_MODEL_TYPE)?;

    if let Some(code) = keys.code(PROJECTED_CS_TYPE)?
        && code != USER_DEFINED
    {
        // Some files have a code but no model type, or a user-defined one.
        if let Some(other) = model_type
            && ![MODEL_TYPE_PROJECTED, USER_DEFINED].contains(&other)
        {
            return Err(unsupported(GT_MODEL_TYPE, other));
        }
        let Crs::ProjectedCrs(crs) = epsg_definition(code)? else {
            return Err(unsupported(PROJECTED_CS_TYPE, code));
        };
        check_linear_unit(&keys, &crs.coordinate_system)?;
        let base = &crs.base_geodetic_crs;
        check_code(&keys, GEOGRAPHIC_TYPE, &base.identifiers)?;
        check_datum_keys(&keys, &base.datum, base.ellipsoidal_cs_unit.as_ref())?;
        return Ok(Crs::ProjectedCrs(crs));
    }
    match model_type {
        Some(MODEL_TYPE_GEOGRAPHIC) => {
            // A projection would be lost, and its metres taken for degrees.
            for key in [PROJECTED_CS_TYPE, PROJECTION, PROJ_COORD_TRANS] {
                if keys.code(key)?.is_some() {
                    return Err(unsupported(GT_MODEL_TYPE, MODEL_TYPE_GEOGRAPHIC));
                }
            }
            Ok(Crs::GeogCrs(Box::new(geographic_crs(&keys)?)))
        }
        // Without a model type, the other keys have to make up a complete
        // projected CRS all the same.
        Some(MODEL_TYPE_PROJECTED) | None => Ok(Crs::ProjectedCrs(Box::new(projected_crs(&keys)?))),
        Some(other) => Err(unsupported(GT_MODEL_TYPE, other)),
    }
}

fn invalid(message: impl Into<String>) -> ParseError {
    ParseError::InvalidGeoKeys {
        message: message.into(),
    }
}

fn unsupported(key: u16, value: impl Into<f64>) -> ParseError {
    ParseError::UnsupportedGeoKeyValue {
        key,
        value: value.into(),
    }
}

fn epsg_definition(code: u16) -> Result<Crs, ParseError> {
    crate::parse_wkt2(&crate::epsg_to_wkt2(code.into())?)
}

/// Whether `identifiers` have an EPSG code, and it is another one than `code`.
fn contradicts(identifiers: &[Identifier], code: u16) -> bool {
    let defined = epsg_code(identifiers);
    defined != 0 && defined != i32::from(code)
}

// ---------------------------------------------------------------------------
// The keys
// ---------------------------------------------------------------------------

/// The GeoKeys of a file. Every entry is known to point inside of its tag, and
/// no key to occur twice.
struct GeoKeys<'a> {
    directory: &'a [u16],
    doubles: &'a [f64],
    /// Bytes, because that is what the entries count.
    ascii: &'a [u8],
    entries: Vec<Entry>,
}

#[derive(Clone, Copy)]
struct Entry {
    key: u16,
    /// The tag that holds the value, or 0 if `offset` itself is the value.
    location: u16,
    count: usize,
    offset: u16,
}

impl Entry {
    fn start(self) -> usize {
        self.offset.into()
    }

    fn wrong_type(self) -> ParseError {
        invalid(format!(
            "the value of GeoKey {} is not of the expected type (it is in tag {})",
            self.key, self.location
        ))
    }
}

impl<'a> GeoKeys<'a> {
    fn new(directory: &'a [u16], doubles: &'a [f64], ascii: &'a str) -> Result<Self, ParseError> {
        let Some((&[version, _, _, number_of_keys], rest)) = directory.split_first_chunk() else {
            return Err(invalid("the directory has no header"));
        };
        if version != 1 {
            return Err(invalid(format!("unknown directory version {version}")));
        }
        let entries = rest
            .get(..4 * usize::from(number_of_keys))
            .ok_or_else(|| {
                invalid(format!(
                    "the directory is too short for {number_of_keys} keys"
                ))
            })?
            .as_chunks()
            .0
            .iter()
            .map(|&[key, location, count, offset]| Entry {
                key,
                location,
                count: count.into(),
                offset,
            })
            .collect::<Vec<_>>();

        let mut seen = HashSet::new();
        for entry in &entries {
            if !seen.insert(entry.key) {
                return Err(invalid(format!("GeoKey {} occurs twice", entry.key)));
            }
            let end = entry.start() + entry.count;
            let is_inside = match entry.location {
                0 => true,
                GEO_KEY_DIRECTORY_TAG => entry.count > 0 && end <= directory.len(),
                GEO_DOUBLE_PARAMS_TAG => entry.count > 0 && end <= doubles.len(),
                // Some writers count the terminating NUL of the tag, which
                // TIFF readers tend to strip.
                GEO_ASCII_PARAMS_TAG => end <= ascii.len() + 1,
                _ => false,
            };
            if !is_inside {
                return Err(invalid(format!(
                    "GeoKey {} has no value at {}..{end} of tag {}",
                    entry.key, entry.offset, entry.location
                )));
            }
        }
        Ok(GeoKeys {
            directory,
            doubles,
            ascii: ascii.as_bytes(),
            entries,
        })
    }

    fn entry(&self, key: u16) -> Option<Entry> {
        self.entries.iter().find(|entry| entry.key == key).copied()
    }

    /// The value of a key that holds a code, unless it is undefined.
    fn code(&self, key: u16) -> Result<Option<u16>, ParseError> {
        let Some(entry) = self.entry(key) else {
            return Ok(None);
        };
        let value = match entry.location {
            0 => entry.offset,
            GEO_KEY_DIRECTORY_TAG => self.directory[entry.start()],
            _ => return Err(entry.wrong_type()),
        };
        Ok((value != UNDEFINED).then_some(value))
    }

    fn required_code(&self, key: u16) -> Result<u16, ParseError> {
        self.code(key)?.ok_or(ParseError::MissingGeoKey { key })
    }

    /// The value of a key that holds a number.
    fn number(&self, key: u16) -> Result<Option<f64>, ParseError> {
        let Some(entry) = self.entry(key) else {
            return Ok(None);
        };
        if entry.location != GEO_DOUBLE_PARAMS_TAG {
            return Err(entry.wrong_type());
        }
        let value = self.doubles[entry.start()];
        if value.is_finite() {
            Ok(Some(value))
        } else {
            Err(unsupported(key, value))
        }
    }

    fn required_number(&self, key: u16) -> Result<f64, ParseError> {
        self.number(key)?.ok_or(ParseError::MissingGeoKey { key })
    }

    /// The value that `synonyms` give, which must not contradict each other.
    fn required_number_of(&self, synonyms: &[u16]) -> Result<f64, ParseError> {
        let mut found = None;
        for &key in synonyms {
            match (found, self.number(key)?) {
                (None, value) => found = value,
                (Some(first), Some(value)) if first != value => {
                    return Err(unsupported(key, value));
                }
                _ => {}
            }
        }
        found.ok_or(ParseError::MissingGeoKey { key: synonyms[0] })
    }

    /// The value of a key that holds text, without the terminators.
    fn text(&self, key: u16) -> Result<Option<String>, ParseError> {
        let Some(entry) = self.entry(key) else {
            return Ok(None);
        };
        if entry.location != GEO_ASCII_PARAMS_TAG {
            return Err(entry.wrong_type());
        }
        let len = self.ascii.len();
        let bytes = &self.ascii[entry.start().min(len)..(entry.start() + entry.count).min(len)];
        let text = String::from_utf8_lossy(bytes);
        Ok(Some(text.trim_end_matches(['|', '\0']).to_string()))
    }

    /// The name in a citation: the whole text, or what follows `label` in the
    /// `PCS Name = Foo|Datum = Bar|` that GDAL and ERDAS IMAGINE write.
    fn citation(&self, key: u16, label: &str) -> Result<Option<String>, ParseError> {
        let Some(text) = self.text(key)? else {
            return Ok(None);
        };
        let name = if text.contains(" = ") {
            text.split('|')
                .filter_map(|part| part.split_once(" = "))
                .find(|(l, _)| *l == label)
                .map(|(_, name)| name)
        } else {
            Some(text.as_str())
        };
        Ok(name
            .map(str::trim)
            .filter(|name| !name.is_empty())
            // `to_wkt2()` does not escape quotes.
            .map(|name| name.replace('"', "'")))
    }
}

// ---------------------------------------------------------------------------
// Units
// ---------------------------------------------------------------------------

fn length_unit(name: &str, metres: f64, code: u16) -> Unit {
    Unit {
        keyword: UnitKeyword::LengthUnit,
        name: name.to_string(),
        conversion_factor: Some(metres),
        identifiers: vec![Identifier::epsg(code.into())],
    }
}

/// The unit of the axes, and of false easting and northing.
fn linear_unit(keys: &GeoKeys) -> Result<Unit, ParseError> {
    match keys.required_code(PROJ_LINEAR_UNITS)? {
        METRE => Ok(length_unit("metre", 1.0, METRE)),
        FOOT => Ok(length_unit("foot", 0.3048, FOOT)),
        US_SURVEY_FOOT => Ok(length_unit(
            "US survey foot",
            0.304800609601219,
            US_SURVEY_FOOT,
        )),
        other => Err(unsupported(PROJ_LINEAR_UNITS, other)),
    }
}

/// Check that the linear unit, if written, is the one that the definition of an
/// EPSG code has. Otherwise, one of the two is wrong about the coordinates.
fn check_linear_unit(keys: &GeoKeys, cs: &CoordinateSystem) -> Result<(), ParseError> {
    let Some(code) = keys.code(PROJ_LINEAR_UNITS)? else {
        return Ok(());
    };
    let defined = cs
        .cs_unit
        .as_ref()
        .or_else(|| cs.axes.first()?.unit.as_ref());
    let agrees = if code == USER_DEFINED {
        // GDAL writes the link of EPSG:3139 by its size.
        let size = keys.required_number(PROJ_LINEAR_UNIT_SIZE)?;
        defined
            .and_then(|unit| unit.conversion_factor)
            .is_some_and(|metres| (metres - size).abs() <= 1e-10 * metres)
    } else {
        defined.is_some_and(|unit| unit.identifiers.contains(&Identifier::epsg(code.into())))
    };
    if agrees {
        Ok(())
    } else {
        Err(unsupported(PROJ_LINEAR_UNITS, code))
    }
}

/// Check that the code of `key`, if written and not user-defined, is the one
/// that `identifiers` have, if they have one.
fn check_code(keys: &GeoKeys, key: u16, identifiers: &[Identifier]) -> Result<(), ParseError> {
    match keys.code(key)? {
        Some(code) if code != USER_DEFINED && contradicts(identifiers, code) => {
            Err(unsupported(key, code))
        }
        _ => Ok(()),
    }
}

/// Check that the datum and prime meridian keys, if written, say what the
/// definition of an EPSG code does. `cs_unit` is the unit of its axes.
fn check_datum_keys(
    keys: &GeoKeys,
    datum: &Datum,
    cs_unit: Option<&Unit>,
) -> Result<(), ParseError> {
    let (identifiers, _, meridian) = datum.parts();
    check_code(keys, GEOG_GEODETIC_DATUM, identifiers)?;

    // Writers differ in whether they give the longitude as the definition
    // writes it, or in degrees.
    let written = meridian.map_or(0.0, |meridian| meridian.irm_longitude);
    let degrees = meridian.map_or(0.0, |meridian| meridian.degrees(cs_unit));
    check_code(
        keys,
        GEOG_PRIME_MERIDIAN,
        meridian.map_or(&[], |meridian| &meridian.identifiers),
    )?;
    if let Some(code) = keys.code(GEOG_PRIME_MERIDIAN)?
        && code != USER_DEFINED
        && (code == GREENWICH) != (degrees == 0.0)
    {
        return Err(unsupported(GEOG_PRIME_MERIDIAN, code));
    }
    if let Some(longitude) = keys.number(GEOG_PRIME_MERIDIAN_LONG)?
        && (longitude - written).abs() > LONGITUDE_TOLERANCE
        && (longitude - degrees).abs() > LONGITUDE_TOLERANCE
    {
        return Err(unsupported(GEOG_PRIME_MERIDIAN_LONG, longitude));
    }
    Ok(())
}

/// The unit of the parameters that are angles.
fn angular_unit(keys: &GeoKeys) -> Result<Option<Unit>, ParseError> {
    match keys.code(GEOG_ANGULAR_UNITS)? {
        None => Ok(None),
        Some(DEGREE) => Ok(Some(Unit {
            identifiers: vec![Identifier::epsg(DEGREE.into())],
            ..Unit::degree()
        })),
        Some(other) => Err(unsupported(GEOG_ANGULAR_UNITS, other)),
    }
}

// ---------------------------------------------------------------------------
// Geographic CRS
// ---------------------------------------------------------------------------

fn geographic_crs(keys: &GeoKeys) -> Result<GeogCrs, ParseError> {
    match keys.code(GEOGRAPHIC_TYPE)? {
        None | Some(USER_DEFINED) => user_defined_geographic_crs(keys),
        // The ellipsoid keys are not read: they can be slightly rounded.
        Some(code) => match epsg_definition(code)? {
            Crs::GeogCrs(crs) => {
                check_datum_keys(keys, &crs.datum, crs.coordinate_system.cs_unit.as_ref())?;
                Ok(*crs)
            }
            _ => Err(unsupported(GEOGRAPHIC_TYPE, code)),
        },
    }
}

fn user_defined_geographic_crs(keys: &GeoKeys) -> Result<GeogCrs, ParseError> {
    let datum_code = keys.required_code(GEOG_GEODETIC_DATUM)?;
    if datum_code == USER_DEFINED {
        return Err(unsupported(GEOG_GEODETIC_DATUM, datum_code));
    }
    let angle_unit = angular_unit(keys)?.ok_or(ParseError::MissingGeoKey {
        key: GEOG_ANGULAR_UNITS,
    })?;
    let prime_meridian = prime_meridian(keys, &angle_unit)?;
    let ellipsoid = ellipsoid(keys)?;
    // The datum has a meridian and an ellipsoid of its own.
    let longitude = prime_meridian.irm_longitude;
    let defined = crate::definitions::datum(datum_code.into());
    let same_meridian = match &defined {
        Some(defined) => (longitude - defined.meridian_degrees).abs() <= LONGITUDE_TOLERANCE,
        // At least, both have to be on the same side of this.
        None => (longitude != 0.0) == is_off_greenwich(datum_code),
    };
    if !same_meridian {
        return Err(if longitude != 0.0 {
            unsupported(GEOG_PRIME_MERIDIAN_LONG, longitude)
        } else {
            unsupported(GEOG_GEODETIC_DATUM, datum_code)
        });
    }
    if let Some(defined) = defined
        && ((ellipsoid.semi_major_axis - defined.semi_major_axis).abs() > AXIS_TOLERANCE
            || (ellipsoid.semi_minor_axis() - defined.semi_minor_axis).abs() > AXIS_TOLERANCE)
    {
        return Err(unsupported(GEOG_GEODETIC_DATUM, datum_code));
    }
    Ok(GeogCrs {
        name: keys
            .citation(GEOG_CITATION, "GCS Name")?
            .unwrap_or_else(|| "unknown".to_string()),
        dynamic: None,
        datum: Datum::ReferenceFrame(GeodeticReferenceFrame {
            name: datum_name(datum_code),
            ellipsoid,
            anchor: None,
            anchor_epoch: None,
            identifiers: vec![Identifier::epsg(datum_code.into())],
            prime_meridian: Some(prime_meridian),
        }),
        coordinate_system: CoordinateSystem {
            cs_type: CsType::Ellipsoidal,
            dimension: 2,
            identifiers: vec![],
            // GeoTIFF has no key for the axis order, and fixes it to this.
            axes: vec![
                Axis::new("Longitude (lon)", "east", Some(1)),
                Axis::new("Latitude (lat)", "north", Some(2)),
            ],
            cs_unit: Some(angle_unit),
        },
        defining_transformations: vec![],
        usages: vec![],
        identifiers: vec![],
        remark: None,
    })
}

/// The name of an EPSG datum, as far as the alias table has it.
fn datum_name(code: u16) -> String {
    GEODETIC_DATUM_ALIASES
        .iter()
        .find(|(_, _, c)| *c == i32::from(code))
        .map_or("unknown", |(_, name, _)| strip_ensemble_suffix(name))
        .to_string()
}

/// Whether an EPSG datum includes a prime meridian other than Greenwich, such as
/// `Batavia (Jakarta)`. These are all of them, the deprecated ones included.
fn is_off_greenwich(datum_code: u16) -> bool {
    matches!(
        datum_code,
        1055 | 1188 | 1189 | 6801..=6811 | 6813..=6821 | 6901..=6904
    )
}

fn ellipsoid(keys: &GeoKeys) -> Result<Ellipsoid, ParseError> {
    if let Some(unit) = keys.code(GEOG_LINEAR_UNITS)?
        && unit != METRE
    {
        return Err(unsupported(GEOG_LINEAR_UNITS, unit));
    }
    let semi_major_axis = keys.required_number(GEOG_SEMI_MAJOR_AXIS)?;
    if semi_major_axis <= 0.0 {
        return Err(unsupported(GEOG_SEMI_MAJOR_AXIS, semi_major_axis));
    }
    // Zero stands for a sphere.
    let ellipsoid = |inverse_flattening| Ellipsoid {
        name: "unknown".to_string(),
        semi_major_axis,
        inverse_flattening,
        unit: None, // metres
        identifiers: vec![],
    };
    // The shape is given by either of two keys.
    let semi_minor = keys.number(GEOG_SEMI_MINOR_AXIS)?;
    match keys.number(GEOG_INV_FLATTENING)? {
        Some(inverse_flattening) => {
            if inverse_flattening != 0.0 && inverse_flattening <= 1.0 {
                return Err(unsupported(GEOG_INV_FLATTENING, inverse_flattening));
            }
            let ellipsoid = ellipsoid(inverse_flattening);
            match semi_minor {
                Some(semi_minor)
                    if (semi_minor - ellipsoid.semi_minor_axis()).abs() > AXIS_TOLERANCE =>
                {
                    Err(unsupported(GEOG_SEMI_MINOR_AXIS, semi_minor))
                }
                _ => Ok(ellipsoid),
            }
        }
        None => {
            let semi_minor = semi_minor.ok_or(ParseError::MissingGeoKey {
                key: GEOG_INV_FLATTENING,
            })?;
            if semi_minor == semi_major_axis {
                return Ok(ellipsoid(0.0));
            }
            let inverse_flattening = semi_major_axis / (semi_major_axis - semi_minor);
            // It is negative if the axes are the wrong way around, and 1 if
            // the ellipsoid is flat.
            if semi_minor <= 0.0 || inverse_flattening <= 1.0 {
                return Err(unsupported(GEOG_SEMI_MINOR_AXIS, semi_minor));
            }
            Ok(ellipsoid(inverse_flattening))
        }
    }
}

fn prime_meridian(keys: &GeoKeys, angle_unit: &Unit) -> Result<PrimeMeridian, ParseError> {
    let irm_longitude = match keys.code(GEOG_PRIME_MERIDIAN)? {
        Some(USER_DEFINED) => keys.required_number(GEOG_PRIME_MERIDIAN_LONG)?,
        // Greenwich is the default of the standard.
        None => keys.number(GEOG_PRIME_MERIDIAN_LONG)?.unwrap_or(0.0),
        Some(GREENWICH) => match keys.number(GEOG_PRIME_MERIDIAN_LONG)? {
            None | Some(0.0) => 0.0,
            Some(longitude) => return Err(unsupported(GEOG_PRIME_MERIDIAN_LONG, longitude)),
        },
        Some(other) => return Err(unsupported(GEOG_PRIME_MERIDIAN, other)),
    };
    Ok(PrimeMeridian {
        name: if irm_longitude == 0.0 {
            "Greenwich".to_string()
        } else {
            "unknown".to_string()
        },
        irm_longitude,
        unit: Some(angle_unit.clone()),
        identifiers: vec![],
    })
}

// ---------------------------------------------------------------------------
// Projected CRS
// ---------------------------------------------------------------------------

/// The keys that give a parameter, by its EPSG code. The standard does not say
/// which key goes with which method, and writers differ: for the origin of
/// Lambert Conic Conformal (2SP), GDAL writes the "false origin" keys, and the
/// example in the standard mixes "center" and "natural origin". They are
/// synonyms here, as in libgeotiff.
fn parameter_keys(epsg_code: i32) -> &'static [u16] {
    match epsg_code {
        // Latitude of natural origin, of false origin
        8801 | 8821 => &[PROJ_NAT_ORIGIN_LAT, PROJ_FALSE_ORIGIN_LAT, PROJ_CENTER_LAT],
        // Longitude of natural origin, of false origin
        8802 | 8822 => &[
            PROJ_NAT_ORIGIN_LONG,
            PROJ_FALSE_ORIGIN_LONG,
            PROJ_CENTER_LONG,
        ],
        // Scale factor at natural origin
        8805 => &[PROJ_SCALE_AT_NAT_ORIGIN, PROJ_SCALE_AT_CENTER],
        // False easting, easting at false origin
        8806 | 8826 => &[
            PROJ_FALSE_EASTING,
            PROJ_FALSE_ORIGIN_EASTING,
            PROJ_CENTER_EASTING,
        ],
        // False northing, northing at false origin
        8807 | 8827 => &[
            PROJ_FALSE_NORTHING,
            PROJ_FALSE_ORIGIN_NORTHING,
            PROJ_CENTER_NORTHING,
        ],
        // Latitude of 1st and 2nd standard parallel
        8823 => &[PROJ_STD_PARALLEL_1],
        8824 => &[PROJ_STD_PARALLEL_2],
        _ => unreachable!("no method in `projection_method` has parameter {epsg_code}"),
    }
}

fn projection_method(keys: &GeoKeys) -> Result<&'static MethodMapping, ParseError> {
    let epsg_code = match keys.required_code(PROJ_COORD_TRANS)? {
        1 => 9807, // Transverse Mercator
        7 if is_named_web_mercator(keys)? => return Err(unsupported(PROJ_COORD_TRANS, 7u16)),
        // Mercator (variant B) and (variant A)
        7 if keys.entry(PROJ_STD_PARALLEL_1).is_some() => 9805,
        7 => 9804,
        8 => 9802,  // Lambert Conic Conformal (2SP)
        9 => 9801,  // Lambert Conic Conformal (1SP)
        11 => 9822, // Albers Equal Area
        22 => 9818, // American Polyconic
        other => return Err(unsupported(PROJ_COORD_TRANS, other)),
    };
    Ok(PROJECTION_METHODS
        .iter()
        .find(|method| method.epsg_code == epsg_code)
        .expect("the table has every method above"))
}

/// Whether a citation names web mercator, such as ESRI's
/// `WGS_1984_Web_Mercator_Auxiliary_Sphere`. GeoKeys have no method for it but
/// plain Mercator, which is off by tens of kilometres.
fn is_named_web_mercator(keys: &GeoKeys) -> Result<bool, ParseError> {
    for key in [PCS_CITATION, GT_CITATION] {
        let letters: String = keys
            .text(key)?
            .unwrap_or_default()
            .chars()
            .filter(char::is_ascii_alphabetic)
            .map(|c| c.to_ascii_lowercase())
            .collect();
        if ["webmercator", "pseudomercator", "googlemapsglobalmercator"]
            .iter()
            .any(|name| letters.contains(name))
        {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Check that the parameters `method` does not have, if written at all, are
/// written as doing nothing, like the scale factor of 1 that GDAL writes for
/// Polyconic. Anything else means that the projection is not what it seems.
fn check_unused_parameters(keys: &GeoKeys, method: &MethodMapping) -> Result<(), ParseError> {
    for key in PROJ_STD_PARALLEL_1..=PROJ_STRAIGHT_VERT_POLE_LONG {
        let is_used = method
            .params
            .iter()
            .any(|param| parameter_keys(param.epsg_code).contains(&key));
        let neutral = match key {
            PROJ_SCALE_AT_NAT_ORIGIN | PROJ_SCALE_AT_CENTER => 1.0,
            _ => 0.0,
        };
        if !is_used
            && let Some(value) = keys.number(key)?
            && value != neutral
        {
            return Err(unsupported(key, value));
        }
    }
    Ok(())
}

fn projected_crs(keys: &GeoKeys) -> Result<ProjectedCrs, ParseError> {
    if let Some(code) = keys.code(PROJECTION)?
        && code != USER_DEFINED
    {
        return Err(unsupported(PROJECTION, code));
    }
    let method = projection_method(keys)?;
    check_unused_parameters(keys, method)?;

    let base = geographic_crs(keys)?;
    let base_unit = base.coordinate_system.cs_unit;
    let angle_unit = match angular_unit(keys)? {
        Some(unit) => unit,
        // The base CRS has a unit of its own, if it is from EPSG.
        None => base_unit
            .clone()
            .filter(Unit::is_degree)
            .ok_or(ParseError::MissingGeoKey {
                key: GEOG_ANGULAR_UNITS,
            })?,
    };
    let linear_unit = linear_unit(keys)?;

    let parameters = method
        .params
        .iter()
        .map(|param| {
            Ok(MapProjectionParameter {
                name: param.epsg_name.to_string(),
                value: keys.required_number_of(parameter_keys(param.epsg_code))?,
                unit: Some(match param.unit_type {
                    UnitType::Angular => angle_unit.clone(),
                    UnitType::Linear => linear_unit.clone(),
                    UnitType::Scale | UnitType::None_ => Unit::unity(),
                }),
                identifiers: vec![Identifier::epsg(param.epsg_code)],
            })
        })
        .collect::<Result<_, ParseError>>()?;

    let name = match keys.citation(PCS_CITATION, "PCS Name")? {
        Some(name) => Some(name),
        None => keys.citation(GT_CITATION, "PCS Name")?,
    };
    Ok(ProjectedCrs {
        name: name.unwrap_or_else(|| "unknown".to_string()),
        base_geodetic_crs: BaseGeodeticCrs {
            keyword: BaseGeodeticCrsKeyword::BaseGeogCrs,
            name: base.name,
            dynamic: base.dynamic,
            datum: base.datum,
            ellipsoidal_cs_unit: base_unit,
            defining_transformations: base.defining_transformations,
            identifiers: base.identifiers,
        },
        map_projection: MapProjection {
            name: "unnamed".to_string(),
            method: MapProjectionMethod {
                name: method.epsg_name.to_string(),
                identifiers: vec![Identifier::epsg(method.epsg_code)],
            },
            parameters,
            identifiers: vec![],
        },
        coordinate_system: CoordinateSystem {
            cs_type: CsType::Cartesian,
            dimension: 2,
            identifiers: vec![],
            axes: vec![
                Axis::new("Easting (E)", "east", Some(1)),
                Axis::new("Northing (N)", "north", Some(2)),
            ],
            cs_unit: Some(linear_unit),
        },
        usages: vec![],
        identifiers: vec![],
        remark: None,
    })
}
