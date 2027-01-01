//! Utilities for working with EPSG coordinate reference system definitions.
//!
//! This crate provides three main capabilities:
//!
//! 1. **EPSG lookup** -- look up the WKT2 or PROJJSON representation of a CRS
//!    by its EPSG code (via [`epsg_to_wkt2`] and [`epsg_to_projjson`]).
//! 2. **Parsing** -- parse OGC WKT2 strings ([`parse_wkt2`]), WKT1 strings in
//!    the GDAL or ESRI dialect ([`parse_wkt1`], [`parse_wkt1_lossy`]),
//!    PROJJSON strings ([`parse_projjson`]), or the GeoKeys of a GeoTIFF
//!    ([`parse_geokeys`]) into structured Rust types.
//! 3. **Conversion** -- convert between WKT2 and PROJJSON using
//!    [`Crs::to_wkt2`] and [`Crs::to_projjson`], or write a PROJ string with
//!    [`Crs::to_proj_string`], or [`Crs::to_proj_string_with_towgs84`] and a
//!    datum shift found by [`shifts_to_wgs84`]. Parsed WKT1 uses the same [`Crs`] types, so
//!    WKT1 -> WKT2 / PROJJSON / PROJ string conversion works the same way.
//!
//! # Crate structure
//!
//! The top-level [`Crs`] enum is the entry point for all parsed CRS data. It
//! dispatches to one of the concrete CRS types:
//!
//! - [`ProjectedCrs`] -- a projected CRS (`PROJCRS`)
//! - [`GeogCrs`] -- a geographic CRS (`GEOGCRS`)
//! - [`GeodCrs`] -- a geodetic CRS (`GEODCRS`)
//! - [`VertCrs`] -- a vertical CRS (`VERTCRS`)
//! - [`CompoundCrs`] -- a compound CRS (`COMPOUNDCRS`)
//!
//! These types and their components (datums, coordinate systems, ellipsoids,
//! etc.) live in the [`crs`] module and are all publicly accessible.
//!
//! # Features
//!
//! - **`definitions`** (enabled by default) -- embeds the definitions of all
//!   supported EPSG codes (about 170 KB) and the datum shifts (about 27 KB),
//!   enabling [`epsg_to_wkt2`], [`epsg_to_projjson`], [`parse_geokeys`], and
//!   [`shifts_to_wgs84`]. The definitions are stored in
//!   a compact form, so these functions build their result on each lookup.
//!
//! # Examples
//!
//! ## Look up an EPSG code
//!
//! ```
//! # #[cfg(feature = "definitions")]
//! # {
//! let wkt = epsg_utils::epsg_to_wkt2(6678).unwrap();
//! let projjson = epsg_utils::epsg_to_projjson(6678).unwrap();
//! # }
//! ```
//!
//! ## Parse WKT2
//!
//! ```
//! let crs = epsg_utils::parse_wkt2(r#"PROJCRS["WGS 84 / UTM zone 31N",
//!     BASEGEOGCRS["WGS 84", DATUM["World Geodetic System 1984",
//!         ELLIPSOID["WGS 84", 6378137, 298.257223563]]],
//!     CONVERSION["UTM zone 31N", METHOD["Transverse Mercator"]],
//!     CS[Cartesian, 2],
//!     ID["EPSG", 32631]]"#).unwrap();
//!
//! assert_eq!(crs.to_epsg(), Some(32631));
//! ```
//!
//! ## Parse PROJJSON
//!
//! ```
//! # #[cfg(feature = "definitions")]
//! # {
//! let projjson = epsg_utils::epsg_to_projjson(6678).unwrap();
//! let crs = epsg_utils::parse_projjson(&projjson).unwrap();
//! assert_eq!(crs.name, "JGD2024 / Japan Plane Rectangular CS X");
//! # }
//! ```
//!
//! ## Convert between WKT2 and PROJJSON
//!
//! ```
//! # #[cfg(feature = "definitions")]
//! # {
//! # let wkt = epsg_utils::epsg_to_wkt2(6678).unwrap();
//! let crs = epsg_utils::parse_wkt2(&wkt).unwrap();
//!
//! // To PROJJSON (serde_json::Value)
//! let projjson_value = crs.to_projjson();
//!
//! // Back to WKT2
//! let wkt2 = crs.to_wkt2();
//! # }
//! ```
//!
//! ## Write a PROJ string
//!
//! For software that takes PROJ strings, such as proj4rs or proj4js. A PROJ
//! string holds less than WKT2 or PROJJSON, so read what
//! [`Crs::to_proj_string`] leaves out before relying on it.
//!
//! ```
//! # #[cfg(feature = "definitions")]
//! # {
//! let crs = epsg_utils::parse_wkt2(&epsg_utils::epsg_to_wkt2(32631).unwrap()).unwrap();
//!
//! assert_eq!(
//!     crs.to_proj_string().unwrap(),
//!     "+proj=utm +zone=31 +datum=WGS84 +units=m +no_defs +type=crs"
//! );
//! # }
//! ```
//!
//! # EPSG Dataset
//!
//! The definitions in this crate are based on the EPSG Dataset v13.113, and
//! include 9,429 CRS definitions (engineering CRS and derived projected CRS are
//! not supported). The 833 datum shifts are from the EPSG Dataset v13.108, by way
//! of the database of PROJ 9.9.1.
//!
//! The EPSG Dataset is owned by the [International Association of Oil & Gas
//! Producers (IOGP)](https://www.iogp.org/). The source definitions included
//! in this crate were downloaded from <https://epsg.org/download-dataset.html>.
//!
//! The data is not under the license of this crate, but under the [EPSG Dataset
//! Terms of Use](https://epsg.org/terms-of-use.html), which also apply to what you
//! pass on. It comes without warranty. Of the datum shifts, this crate changed the
//! signs of the rotations and the units where needed, as the terms permit.

pub mod crs;
#[cfg(feature = "definitions")]
mod datum_shifts;
#[cfg(feature = "definitions")]
mod definitions;
mod error;
#[cfg(feature = "definitions")]
mod geokeys;
mod proj_string;
mod projjson;
mod wkt1;
mod wkt2;

pub use crs::{CompoundCrs, Crs, GeodCrs, GeogCrs, ProjectedCrs, VertCrs};
#[cfg(feature = "definitions")]
pub use datum_shifts::{DatumShift, shifts_to_wgs84};
pub use error::{ParseError, ProjStringError};

/// Parse a WKT2 string into a [`Crs`].
pub fn parse_wkt2(input: &str) -> Result<Crs, ParseError> {
    wkt2::Parser::new(input).parse_crs()
}

/// Parse a WKT1 string (GDAL or ESRI dialect) into a [`Crs`].
///
/// Both the GDAL dialect (deriving from OGC 01-009, e.g. `gdalsrsinfo`
/// output) and the ESRI dialect (`.prj` files) are accepted; the dialect is
/// detected per node.
///
/// # Name normalization
///
/// Projection method and parameter names are mapped to their EPSG
/// equivalents. Datum, ellipsoid, and unit names are restored to official
/// EPSG names via embedded ESRI alias tables (so `D_NAD_1983_2011` becomes
/// `NAD83 (National Spatial Reference System 2011)`), and gain the
/// corresponding EPSG identifier. **CRS names are not normalized**: a
/// `PROJCS`, `VERT_CS`, or `GEOCCS` name is kept verbatim, and an ESRI
/// `GEOGCS` name only has its `GCS_` prefix and underscores cleaned up, which
/// does not generally produce the official EPSG name.
///
/// # Errors
///
/// - [`ParseError::LossyWkt1Node`] -- the input carries information that
///   cannot be represented in [`Crs`]: `TOWGS84`, `EXTENSION`, `METADATA`, or
///   a non-zero ESRI `Vertical_Shift`. Use [`parse_wkt1_lossy`] to discard
///   these nodes instead. The `EXTENSION` with which GDAL marks web mercator
///   (EPSG:3857) is understood and is not an error.
/// - [`ParseError::UnsupportedWkt1Node`] -- a construct this crate does not
///   model, such as `LOCAL_CS`, `FITTED_CS`, an unusable axis count, or a
///   `COMPD_CS` that is not a horizontal CRS followed by a vertical one.
/// - [`ParseError::MissingWkt1Node`] -- a required node is absent, notably
///   `UNIT`, without which coordinate and parameter values are meaningless,
///   or a `PARAMETER` that has no safe default (a second standard parallel).
/// - [`ParseError::UnknownProjectionMethod`] /
///   [`ParseError::UnknownParameter`] /
///   [`ParseError::UnsupportedParameterValue`] -- the projection could not be
///   resolved against the mapping tables.
/// - the syntax errors shared with [`parse_wkt2`].
///
/// # Axis order
///
/// WKT1 may omit `AXIS`, and ESRI always does. Like PROJ, this reads:
///
/// - a `GEOGCS` as **longitude, latitude**, unless it has an EPSG or ESRI
///   `AUTHORITY`, which stands for that authority's own order (latitude first
///   for nearly every code, including EPSG:4326);
/// - a `PROJCS` as easting, northing, except for polar, Krovak, and South
///   Orientated methods, whose axes point elsewhere.
///
/// # Deviation from OGC 01-009
///
/// OGC 01-009 expresses `PRIMEM` longitudes in the `GEOGCS` angular unit, but
/// GDAL and ESRI always write degrees. When that unit is not degrees, a
/// longitude matching the meridian's known value in degrees is read as such.
pub fn parse_wkt1(input: &str) -> Result<Crs, ParseError> {
    wkt1::parse(input, false)
}

/// Same as [`parse_wkt1`], but discards the nodes that cannot be represented
/// in [`Crs`] (`TOWGS84`, `EXTENSION`, `METADATA`, non-zero ESRI
/// `Vertical_Shift`) instead of failing.
///
/// Datum-shift information is lost. Every other error of [`parse_wkt1`] still
/// applies: this relaxes what may be *thrown away*, not what may be guessed.
pub fn parse_wkt1_lossy(input: &str) -> Result<Crs, ParseError> {
    wkt1::parse(input, true)
}

/// Parse a PROJJSON string into a [`ProjectedCrs`].
pub fn parse_projjson(input: &str) -> Result<ProjectedCrs, ParseError> {
    projjson::reader::parse_projjson(input)
}

/// Parse the GeoKeys with which a GeoTIFF describes its CRS into a [`Crs`].
///
/// `directory`, `doubles`, and `ascii` are the values of the TIFF tags 34735
/// (`GeoKeyDirectoryTag`), 34736 (`GeoDoubleParamsTag`), and 34737
/// (`GeoAsciiParamsTag`). Pass an empty slice or string for a tag that the file
/// does not have.
///
/// - If `ProjectedCSTypeGeoKey` has an EPSG code, the result is its definition.
///   The model type, `ProjLinearUnitsGeoKey`, and the keys with the code of the
///   geographic CRS, the datum, and the prime meridian (or its longitude) must
///   agree with it, if the file has them.
/// - If the model type is geographic, it is the definition of
///   `GeographicTypeGeoKey`, with which the datum and prime meridian keys must
///   agree in the same way, or else a CRS built from the datum code and the
///   ellipsoid. The ellipsoid is given by its semi-major axis and either its
///   inverse flattening or its semi-minor axis. The file must not have
///   `ProjectedCSTypeGeoKey`, `ProjectionGeoKey`, or `ProjCoordTransGeoKey`.
/// - Otherwise, it is a projected CRS built on that geographic CRS from the
///   projection method and its parameters. The methods supported are Transverse
///   Mercator, American Polyconic, Lambert Conic Conformal (1SP and 2SP), Albers
///   Equal Area, and Mercator (variants A and B).
///
/// The GeoTIFF standard does not say which keys a method takes. The natural
/// origin, false origin, and center keys are therefore read as synonyms, as
/// libgeotiff does.
///
/// Vertical keys are ignored: the result is the horizontal CRS only. So is
/// `GeogAngularUnitsGeoKey` if the result is the definition of an EPSG code.
///
/// # Errors
///
/// What cannot be read is an error, and never falls back to something simpler,
/// such as the geographic CRS that a projected CRS is based on.
///
/// - [`ParseError::InvalidGeoKeys`] -- the directory is truncated, a key occurs
///   twice, or an entry points outside of its tag.
/// - [`ParseError::MissingGeoKey`] -- a key that the CRS needs is absent, such
///   as a parameter of the projection.
/// - [`ParseError::UnsupportedGeoKeyValue`] -- a value that is not supported,
///   or that contradicts another key. This includes any other projection
///   method, any unit but the degree, the metre, the foot, and the US survey
///   foot, and `ProjectionGeoKey` with a code. For a CRS built from a datum
///   code, it also includes a user-defined datum, a prime meridian given by a
///   code other than Greenwich, and a datum whose meridian or ellipsoid is not
///   the one that the file gives (checked as far as an embedded CRS uses the
///   datum; of any other datum, only whether it is on Greenwich).
///   Mercator is one too if a citation calls it web mercator, which GeoKeys
///   cannot tell apart.
/// - [`ParseError::UnknownEpsgCode`] -- an EPSG code that is not embedded.
///
/// # Example
///
/// ```
/// let directory = [
///     1, 1, 0, 11, // version 1.1.0, 11 keys
///     1024, 0, 1, 1, // GTModelTypeGeoKey: projected
///     2048, 0, 1, 4267, // GeographicTypeGeoKey: NAD27
///     2054, 0, 1, 9102, // GeogAngularUnitsGeoKey: degree
///     3072, 0, 1, 32767, // ProjectedCSTypeGeoKey: user-defined
///     3074, 0, 1, 32767, // ProjectionGeoKey: user-defined
///     3075, 0, 1, 22, // ProjCoordTransGeoKey: Polyconic
///     3076, 0, 1, 9001, // ProjLinearUnitsGeoKey: metre
///     3080, 34736, 1, 1, // ProjNatOriginLongGeoKey
///     3081, 34736, 1, 0, // ProjNatOriginLatGeoKey
///     3082, 34736, 1, 2, // ProjFalseEastingGeoKey
///     3083, 34736, 1, 3, // ProjFalseNorthingGeoKey
/// ];
/// let doubles = [37.5, -102.25, 0.0, 0.0];
///
/// let crs = epsg_utils::parse_geokeys(&directory, &doubles, "").unwrap();
/// assert_eq!(
///     crs.to_proj_string().unwrap(),
///     "+proj=poly +lat_0=37.5 +lon_0=-102.25 +x_0=0 +y_0=0 +datum=NAD27 +units=m +no_defs +type=crs"
/// );
/// ```
#[cfg(feature = "definitions")]
pub fn parse_geokeys(directory: &[u16], doubles: &[f64], ascii: &str) -> Result<Crs, ParseError> {
    geokeys::parse(directory, doubles, ascii)
}

/// Look up the WKT2 string for an EPSG code.
///
/// Returns the WKT2 string exactly as the EPSG Dataset publishes it (on a
/// single line), or an error if the code is not found.
///
/// The string is built from the embedded definitions on each call. Keep the
/// result if you need it repeatedly. The first call inflates the embedded
/// definitions (about 1 MB of memory, kept for the life of the process).
#[cfg(feature = "definitions")]
pub fn epsg_to_wkt2(code: i32) -> Result<String, ParseError> {
    definitions::wkt2(code).ok_or(ParseError::UnknownEpsgCode { code })
}

/// Look up the PROJJSON string for an EPSG code.
///
/// Returns the PROJJSON as compact (single-line) JSON, or an error if the code
/// is not found.
///
/// PROJJSON is not embedded in the crate. Each call converts the WKT2
/// definition, which is the same as
/// `parse_wkt2(&epsg_to_wkt2(code)?)?.to_projjson().to_string()`. Keep the
/// result if you need it repeatedly.
#[cfg(feature = "definitions")]
pub fn epsg_to_projjson(code: i32) -> Result<String, ParseError> {
    let crs = parse_wkt2(&epsg_to_wkt2(code)?)?;
    Ok(crs.to_projjson().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_epsg_found() {
        let crs = parse_wkt2(
            r#"PROJCRS["test",
                BASEGEOGCRS["x",DATUM["d",ELLIPSOID["e",6378137,298.257]]],
                CONVERSION["y",METHOD["m"]],
                CS[Cartesian,2],
                ID["EPSG",32631]]"#,
        )
        .unwrap();
        assert_eq!(crs.to_epsg(), Some(32631));
    }

    #[test]
    fn to_epsg_not_found() {
        let crs = parse_wkt2(
            r#"PROJCRS["test",
                BASEGEOGCRS["x",DATUM["d",ELLIPSOID["e",6378137,298.257]]],
                CONVERSION["y",METHOD["m"]],
                CS[Cartesian,2]]"#,
        )
        .unwrap();
        assert_eq!(crs.to_epsg(), None);
    }
}

/// Tests of the embedded definitions.
#[cfg(all(test, feature = "definitions"))]
mod definitions_tests {
    use super::*;

    #[test]
    fn epsg_to_wkt2_6678() {
        let wkt = epsg_to_wkt2(6678).unwrap();
        assert!(wkt.starts_with("PROJCRS["));
        let Crs::ProjectedCrs(crs) = parse_wkt2(&wkt).unwrap() else {
            panic!("expected ProjectedCrs");
        };
        assert_eq!(crs.name, "JGD2024 / Japan Plane Rectangular CS X");
    }

    /// The text comes back exactly as EPSG publishes it. `generate-definitions`
    /// checks this for every definition when it writes the store; this guards
    /// the reader. EPSG:4289 has a bracket in a name and a number with many
    /// digits.
    #[test]
    fn epsg_to_wkt2_exact_text() {
        assert_eq!(
            epsg_to_wkt2(4289).unwrap(),
            concat!(
                r#"GEOGCRS["Amersfoort",DATUM["Amersfoort",ELLIPSOID["Bessel 1841","#,
                r#"6377397.155,299.1528128,LENGTHUNIT["metre",1,ID["EPSG",9001]],"#,
                r#"ID["EPSG",7004]],ID["EPSG",6289]],CS[ellipsoidal,2,ID["EPSG",6422]],"#,
                r#"AXIS["Geodetic latitude (Lat)",north],"#,
                r#"AXIS["Geodetic longitude (Lon)",east],"#,
                r#"ANGLEUNIT["degree",0.0174532925199433,ID["EPSG",9102]],"#,
                r#"DEFININGTRANSFORMATION["Amersfoort to ETRS89-NLD [AGRS2010] (9)","#,
                r#"ID["EPSG",11481]],ID["EPSG",4289]]"#,
            )
        );
    }

    #[test]
    fn epsg_to_projjson_6678() {
        let json = epsg_to_projjson(6678).unwrap();
        assert!(json.contains("\"ProjectedCRS\""));
        let crs = parse_projjson(&json).unwrap();
        assert_eq!(crs.name, "JGD2024 / Japan Plane Rectangular CS X");
    }

    // -----------------------------------------------------------------------
    // Lookup tests covering every CRS type
    // -----------------------------------------------------------------------

    /// EPSG:4326 -- GEOGCRS (WGS 84), the most widely used geographic CRS.
    #[test]
    fn lookup_geogcrs_4326() {
        let wkt = epsg_to_wkt2(4326).unwrap();
        let Crs::GeogCrs(crs) = parse_wkt2(&wkt).unwrap() else {
            panic!("expected GeogCrs");
        };
        assert_eq!(crs.name, "WGS 84");
        assert_eq!(crs.to_epsg(), Some(4326));
    }

    /// EPSG:4978 -- GEODCRS (WGS 84 geocentric).
    #[test]
    fn lookup_geodcrs_4978() {
        let wkt = epsg_to_wkt2(4978).unwrap();
        let Crs::GeodCrs(crs) = parse_wkt2(&wkt).unwrap() else {
            panic!("expected GeodCrs");
        };
        assert_eq!(crs.name, "WGS 84");
        assert_eq!(crs.to_epsg(), Some(4978));
    }

    /// EPSG:5714 -- VERTCRS (MSL height).
    #[test]
    fn lookup_vertcrs_5714() {
        let wkt = epsg_to_wkt2(5714).unwrap();
        let Crs::VertCrs(crs) = parse_wkt2(&wkt).unwrap() else {
            panic!("expected VertCrs");
        };
        assert_eq!(crs.name, "MSL height");
        assert_eq!(crs.to_epsg(), Some(5714));
    }

    /// EPSG:10364 -- derived VERTCRS (Cascais depth, uses BASEVERTCRS).
    #[test]
    fn lookup_derived_vertcrs_10364() {
        let wkt = epsg_to_wkt2(10364).unwrap();
        let Crs::VertCrs(crs) = parse_wkt2(&wkt).unwrap() else {
            panic!("expected VertCrs");
        };
        assert_eq!(crs.name, "Cascais depth");
        assert!(matches!(crs.source, crs::VertCrsSource::Derived { .. }));
    }

    /// EPSG:9518 -- COMPOUNDCRS (WGS 84 + EGM2008 height).
    #[test]
    fn lookup_compoundcrs_9518() {
        let wkt = epsg_to_wkt2(9518).unwrap();
        let Crs::CompoundCrs(crs) = parse_wkt2(&wkt).unwrap() else {
            panic!("expected CompoundCrs");
        };
        assert_eq!(crs.name, "WGS 84 + EGM2008 height");
        assert_eq!(crs.to_epsg(), Some(9518));
    }

    /// EPSG:32631 -- PROJCRS (WGS 84 / UTM zone 31N).
    #[test]
    fn lookup_projcrs_32631() {
        let wkt = epsg_to_wkt2(32631).unwrap();
        let Crs::ProjectedCrs(crs) = parse_wkt2(&wkt).unwrap() else {
            panic!("expected ProjectedCrs");
        };
        assert_eq!(crs.name, "WGS 84 / UTM zone 31N");
        assert_eq!(crs.to_epsg(), Some(32631));
    }

    /// EPSG:2000 -- first code in the dataset (boundary test).
    #[test]
    fn lookup_first_code_2000() {
        let wkt = epsg_to_wkt2(2000).unwrap();
        let crs = parse_wkt2(&wkt).unwrap();
        assert_eq!(crs.to_epsg(), Some(2000));
    }

    /// EPSG:32766 -- last code in the dataset (boundary test).
    #[test]
    fn lookup_last_code_32766() {
        let wkt = epsg_to_wkt2(32766).unwrap();
        let crs = parse_wkt2(&wkt).unwrap();
        assert_eq!(crs.to_epsg(), Some(32766));
    }

    /// The looked-up PROJJSON reads back through `parse_projjson`
    /// (projected CRSs only, since `parse_projjson` supports nothing else yet).
    #[test]
    fn epsg_to_projjson_parses_back() {
        for code in [2000, 6678, 32631] {
            let json = epsg_to_projjson(code).unwrap();
            assert_eq!(parse_projjson(&json).unwrap().to_epsg(), Some(code));
        }
    }

    #[test]
    fn epsg_to_wkt2_unknown() {
        assert!(matches!(
            epsg_to_wkt2(99999),
            Err(ParseError::UnknownEpsgCode { code: 99999 })
        ));
    }

    /// Every embedded definition converts to PROJJSON that carries its own
    /// EPSG code. PROJJSON is derived from WKT2 at lookup time, so this is the
    /// only place where the conversion is exercised for the whole dataset.
    #[test]
    fn epsg_to_projjson_all_codes() {
        for code in definitions::codes() {
            let json = epsg_to_projjson(code)
                .unwrap_or_else(|e| panic!("EPSG:{code} failed to convert: {e}"));
            let value: serde_json::Value = serde_json::from_str(&json).unwrap();
            assert_eq!(value["id"]["authority"], "EPSG", "EPSG:{code}");
            assert_eq!(value["id"]["code"], code, "EPSG:{code}");
        }
    }

    /// WKT2 -> `Crs` -> WKT2 keeps every node of every embedded definition.
    ///
    /// The parser skips nodes it does not know, which is how
    /// `DEFININGTRANSFORMATION` used to be lost. Comparing the text itself
    /// would not work: the writer normalises numbers (`1972.0` to `1972`).
    #[test]
    fn to_wkt2_keeps_every_node() {
        /// How often each `KEYWORD[` occurs outside quoted strings.
        fn keywords(wkt: &str) -> std::collections::BTreeMap<&str, usize> {
            let mut counts = std::collections::BTreeMap::new();
            // Every other piece is outside the quotes.
            for outside in wkt.split('"').step_by(2) {
                for (end, _) in outside.match_indices('[') {
                    let start = outside[..end]
                        .rfind(|c: char| !c.is_ascii_uppercase())
                        .map_or(0, |i| i + 1);
                    *counts.entry(&outside[start..end]).or_default() += 1;
                }
            }
            counts
        }

        for code in definitions::codes() {
            let wkt = epsg_to_wkt2(code).unwrap();
            let written = parse_wkt2(&wkt).unwrap().to_wkt2();
            assert_eq!(keywords(&written), keywords(&wkt), "EPSG:{code}");
        }
    }

    #[test]
    fn epsg_to_projjson_unknown() {
        assert!(matches!(
            epsg_to_projjson(99999),
            Err(ParseError::UnknownEpsgCode { code: 99999 })
        ));
    }
}
