//! Tests for the PROJ string writer.
//!
//! The expected strings are what PROJ 9.8.1 writes for the same input
//! (`CRS.from_wkt(wkt).to_proj4()` in pyproj 3.8.0), committed here so the
//! tests run without PROJ. Where this crate differs from PROJ on purpose, the
//! test says so.

use crate::crs::*;
use crate::{ProjStringError, parse_wkt1, parse_wkt2};

use super::mappings::equivalent_name;
use super::writer::format_number;

fn proj(wkt: &str) -> String {
    parse_wkt2(wkt).unwrap().to_proj_string().unwrap()
}

fn proj_error(wkt: &str) -> ProjStringError {
    parse_wkt2(wkt).unwrap().to_proj_string().unwrap_err()
}

fn proj_wkt1(wkt: &str) -> String {
    parse_wkt1(wkt).unwrap().to_proj_string().unwrap()
}

/// A datum that has no name in PROJ strings, on an ellipsoid that has.
const GRS80: &str = r#"DATUM["Some datum",ELLIPSOID["GRS 1980",6378137,298.257222101]]"#;
const EAST_NORTH: &str = r#"AXIS["(E)",east],AXIS["(N)",north]"#;
const METRE: &str = r#"LENGTHUNIT["metre",1]"#;

/// A projected CRS with the given `CONVERSION` body.
fn projected_with(datum: &str, conversion: &str, axes: &str, unit: &str) -> String {
    format!(
        r#"PROJCRS["test",BASEGEOGCRS["base",{datum}],
            CONVERSION["conversion",{conversion}],
            CS[Cartesian,2],{axes},{unit}]"#
    )
}

/// A projected CRS on GRS 1980 in metres.
fn projected(conversion: &str, axes: &str) -> String {
    projected_with(GRS80, conversion, axes, METRE)
}

// ---------------------------------------------------------------------------
// Number formatting
// ---------------------------------------------------------------------------

#[test]
fn numbers_are_written_like_printf_15g() {
    assert_eq!(format_number(0.0), "0");
    assert_eq!(format_number(-0.0), "0");
    assert_eq!(format_number(40.0), "40");
    assert_eq!(format_number(-2.0), "-2");
    assert_eq!(format_number(0.9996), "0.9996");
    assert_eq!(format_number(140.833333333334), "140.833333333334");
    assert_eq!(format_number(6378137.0), "6378137");
    assert_eq!(format_number(10000000.0), "10000000");
    assert_eq!(format_number(1200.0 / 3937.0), "0.304800609601219");
    assert_eq!(format_number(0.00001234), "1.234e-05");
    assert_eq!(format_number(0.0001234), "0.0001234");
    assert_eq!(format_number(1.5e20), "1.5e+20");
    assert_eq!(format_number(123456789012345678.0), "1.23456789012346e+17");
}

#[test]
fn numbers_lose_unit_conversion_noise() {
    // 55 grad in degrees
    assert_eq!(format_number(49.50000000000011), "49.5");
    assert_eq!(format_number(0.1 + 0.2), "0.3");
    // A run of nines is noise that 15 digits still show.
    assert_eq!(format_number(2.99999999999999), "3");
    assert_eq!(format_number(1.23499999999999), "1.235");
}

#[test]
fn names_are_compared_like_proj() {
    assert!(equivalent_name(
        "Transverse_Mercator",
        "transverse mercator"
    ));
    assert!(equivalent_name(
        "Lambert Conic Conformal (2SP)",
        "Lambert_Conic_Conformal_2SP"
    ));
    assert!(equivalent_name(
        "North American Datum 1983",
        "North_American_Datum_83"
    ));
    assert!(!equivalent_name(
        "North American Datum 1983",
        "North American Datum 1927"
    ));
    assert!(!equivalent_name(
        "Mercator (variant A)",
        "Mercator (variant B)"
    ));
}

// ---------------------------------------------------------------------------
// The embedded EPSG definitions
// ---------------------------------------------------------------------------

#[cfg(feature = "definitions")]
fn epsg(code: i32) -> Result<String, ProjStringError> {
    parse_wkt2(&crate::epsg_to_wkt2(code).unwrap())
        .unwrap()
        .to_proj_string()
}

#[test]
#[cfg(feature = "definitions")]
fn epsg_definitions() {
    #[rustfmt::skip]
    let expected: &[(i32, &str)] = &[
        // Geographic, geocentric, and compound
        (4326, "+proj=longlat +datum=WGS84 +no_defs +type=crs"),
        (4269, "+proj=longlat +datum=NAD83 +no_defs +type=crs"),
        (4267, "+proj=longlat +datum=NAD27 +no_defs +type=crs"),
        (4301, "+proj=longlat +ellps=bessel +no_defs +type=crs"),
        (4807, "+proj=longlat +ellps=clrk80ign +pm=paris +no_defs +type=crs"),
        (4901, "+proj=longlat +a=6376523 +rf=308.64 +pm=2.33720833333333 +no_defs +type=crs"),
        (4979, "+proj=longlat +datum=WGS84 +no_defs +type=crs"),
        (4978, "+proj=geocent +datum=WGS84 +units=m +no_defs +type=crs"),
        (3822, "+proj=geocent +ellps=GRS80 +units=m +no_defs +type=crs"),
        (9518, "+proj=longlat +datum=WGS84 +vunits=m +no_defs +type=crs"),
        (7405, "+proj=tmerc +lat_0=49 +lon_0=-2 +k=0.9996012717 +x_0=400000 +y_0=-100000 +ellps=airy +units=m +vunits=m +no_defs +type=crs"),
        // Transverse Mercator and UTM
        (32631, "+proj=utm +zone=31 +datum=WGS84 +units=m +no_defs +type=crs"),
        (32735, "+proj=utm +zone=35 +south +datum=WGS84 +units=m +no_defs +type=crs"),
        (6678, "+proj=tmerc +lat_0=40 +lon_0=140.833333333334 +k=0.9999 +x_0=0 +y_0=0 +ellps=GRS80 +units=m +no_defs +type=crs"),
        (27700, "+proj=tmerc +lat_0=49 +lon_0=-2 +k=0.9996012717 +x_0=400000 +y_0=-100000 +ellps=airy +units=m +no_defs +type=crs"),
        (2000, "+proj=tmerc +lat_0=0 +lon_0=-62 +k=0.9995 +x_0=400000 +y_0=0 +a=6378249.145 +rf=293.465 +units=m +no_defs +type=crs"),
        (22275, "+proj=tmerc +axis=wsu +lat_0=0 +lon_0=15 +k=1 +x_0=0 +y_0=0 +a=6378249.145 +rf=293.4663077 +units=m +no_defs +type=crs"),
        // Mercator
        (3857, "+proj=merc +a=6378137 +b=6378137 +lat_ts=0 +lon_0=0 +x_0=0 +y_0=0 +k=1 +units=m +nadgrids=@null +wktext +no_defs +type=crs"),
        (3395, "+proj=merc +lon_0=0 +k=1 +x_0=0 +y_0=0 +datum=WGS84 +units=m +no_defs +type=crs"),
        (3994, "+proj=merc +lat_ts=-41 +lon_0=100 +x_0=0 +y_0=0 +datum=WGS84 +units=m +no_defs +type=crs"),
        // Conic
        (27561, "+proj=lcc +lat_1=49.5 +lat_0=49.5 +lon_0=0 +k_0=0.999877341 +x_0=600000 +y_0=200000 +ellps=clrk80ign +pm=paris +units=m +no_defs +type=crs"),
        (2154, "+proj=lcc +lat_0=46.5 +lon_0=3 +lat_1=49 +lat_2=44 +x_0=700000 +y_0=6600000 +ellps=GRS80 +units=m +no_defs +type=crs"),
        (2263, "+proj=lcc +lat_0=40.166666666667 +lon_0=-74 +lat_1=41.0333333333336 +lat_2=40.6666666666669 +x_0=300000 +y_0=0 +datum=NAD83 +units=us-ft +no_defs +type=crs"),
        (6966, "+proj=lcc +lat_0=44.7833333333336 +lon_0=-87 +lat_1=45.4833333333336 +lat_2=47.0833333333336 +x_0=609601.219202438 +y_0=0 +k_0=1.0000382 +datum=NAD27 +units=us-ft +no_defs +type=crs"),
        (5070, "+proj=aea +lat_0=23 +lon_0=-96 +lat_1=29.5 +lat_2=45.5 +x_0=0 +y_0=0 +datum=NAD83 +units=m +no_defs +type=crs"),
        // Oblique
        (2056, "+proj=somerc +lat_0=46.9524055555558 +lon_0=7.43958333333361 +k_0=1 +x_0=2600000 +y_0=1200000 +ellps=bessel +units=m +no_defs +type=crs"),
        (29873, "+proj=omerc +lat_0=4 +lonc=115 +alpha=53.3158204722225 +gamma=53.1301023611114 +k=0.99984 +x_0=590476.87 +y_0=442857.65 +ellps=evrstSS +units=m +no_defs +type=crs"),
        (3078, "+proj=omerc +no_uoff +lat_0=45.3091666666669 +lonc=-86 +alpha=337.25556 +gamma=337.25556 +k=0.9996 +x_0=2546731.496 +y_0=-4354009.816 +datum=NAD83 +units=m +no_defs +type=crs"),
        (29701, "+proj=labrd +lat_0=-18.9 +lon_0=44.1 +azi=18.9 +k=0.9995 +x_0=400000 +y_0=800000 +ellps=intl +pm=paris +units=m +no_defs +type=crs"),
        (5514, "+proj=krovak +lat_0=49.5 +lon_0=24.8333333333336 +alpha=30.2881397527781 +k=0.9999 +x_0=0 +y_0=0 +ellps=bessel +units=m +no_defs +type=crs"),
        (2065, "+proj=krovak +axis=swu +lat_0=49.5 +lon_0=42.5 +alpha=30.2881397527781 +k=0.9999 +x_0=0 +y_0=0 +ellps=bessel +pm=ferro +units=m +no_defs +type=crs"),
        // Azimuthal
        (3031, "+proj=stere +lat_0=-90 +lat_ts=-71 +lon_0=0 +x_0=0 +y_0=0 +datum=WGS84 +units=m +no_defs +type=crs"),
        (5041, "+proj=stere +lat_0=90 +lon_0=0 +k=0.994 +x_0=2000000 +y_0=2000000 +datum=WGS84 +units=m +no_defs +type=crs"),
        (28992, "+proj=sterea +lat_0=52.1561605555558 +lon_0=5.38763888888917 +k=0.9999079 +x_0=155000 +y_0=463000 +ellps=bessel +units=m +no_defs +type=crs"),
        (3035, "+proj=laea +lat_0=52 +lon_0=10 +x_0=4321000 +y_0=3210000 +ellps=GRS80 +units=m +no_defs +type=crs"),
        (3993, "+proj=aeqd +guam +lat_0=13.4724663527781 +lon_0=144.748750705556 +x_0=50000 +y_0=50000 +ellps=clrk66 +units=m +no_defs +type=crs"),
        // Others, with unusual ellipsoids and units
        (3410, "+proj=cea +lat_ts=30 +lon_0=0 +x_0=0 +y_0=0 +R=6371228 +units=m +no_defs +type=crs"),
        (4087, "+proj=eqc +lat_ts=0 +lat_0=0 +lon_0=0 +x_0=0 +y_0=0 +datum=WGS84 +units=m +no_defs +type=crs"),
        (8857, "+proj=eqearth +lon_0=0 +x_0=0 +y_0=0 +datum=WGS84 +units=m +no_defs +type=crs"),
        (27200, "+proj=nzmg +lat_0=-41 +lon_0=173 +x_0=2510000 +y_0=6023150 +ellps=intl +units=m +no_defs +type=crs"),
        (2066, "+proj=cass +lat_0=11.2521786111114 +lon_0=-60.6860088888892 +x_0=37718.66159325 +y_0=36209.91512952 +a=6378293.64520876 +rf=294.260676369257 +to_meter=0.201166195164 +no_defs +type=crs"),
        (3139, "+proj=cass +hyperbolic +lat_0=-16.2500000000003 +lon_0=179.333333333334 +x_0=251727.9155424 +y_0=334519.953768 +a=6378306.3696 +rf=293.466307655625 +units=link +no_defs +type=crs"),
    ];
    for (code, expected) in expected {
        assert_eq!(epsg(*code).as_deref(), Ok(*expected), "EPSG:{code}");
    }
}

#[test]
#[cfg(feature = "definitions")]
fn epsg_definitions_without_a_proj_string() {
    // MSL height: a vertical CRS on its own
    assert!(matches!(
        epsg(5714),
        Err(ProjStringError::UnsupportedCrs { .. })
    ));
    // Cascais depth: a derived vertical CRS
    assert!(matches!(
        epsg(10364),
        Err(ProjStringError::UnsupportedCrs { .. })
    ));
    // A compound CRS with a derived vertical CRS
    assert!(matches!(
        epsg(8700),
        Err(ProjStringError::UnsupportedCrs { .. })
    ));
    // Carthage / Tunisia Mining Grid: PROJ has no such projection
    assert_eq!(
        epsg(22300),
        Err(ProjStringError::UnsupportedMethod {
            name: "Tunisia Mining Grid".to_string()
        })
    );
}

#[test]
#[cfg(feature = "definitions")]
fn from_projjson() {
    let crs = crate::parse_projjson(&crate::epsg_to_projjson(6678).unwrap()).unwrap();
    assert_eq!(
        crs.to_proj_string().unwrap(),
        "+proj=tmerc +lat_0=40 +lon_0=140.833333333334 +k=0.9999 +x_0=0 +y_0=0 +ellps=GRS80 +units=m +no_defs +type=crs"
    );
}

// ---------------------------------------------------------------------------
// WKT1 input
// ---------------------------------------------------------------------------

#[test]
fn from_wkt1_gdal() {
    let proj = proj_wkt1(
        r#"PROJCS["NTF (Paris) / Lambert Nord France",GEOGCS["NTF (Paris)",DATUM["Nouvelle_Triangulation_Francaise_Paris",SPHEROID["Clarke 1880 (IGN)",6378249.2,293.466021293627,AUTHORITY["EPSG","7011"]],AUTHORITY["EPSG","6807"]],PRIMEM["Paris",2.33722917,AUTHORITY["EPSG","8903"]],UNIT["grad",0.0157079632679489,AUTHORITY["EPSG","9105"]],AUTHORITY["EPSG","4807"]],PROJECTION["Lambert_Conformal_Conic_1SP"],PARAMETER["latitude_of_origin",55],PARAMETER["central_meridian",0],PARAMETER["scale_factor",0.999877341],PARAMETER["false_easting",600000],PARAMETER["false_northing",200000],UNIT["metre",1,AUTHORITY["EPSG","9001"]],AXIS["Easting",EAST],AXIS["Northing",NORTH],AUTHORITY["EPSG","27561"]]"#,
    );
    assert_eq!(
        proj,
        "+proj=lcc +lat_1=49.5 +lat_0=49.5 +lon_0=0 +k_0=0.999877341 +x_0=600000 +y_0=200000 +ellps=clrk80ign +pm=paris +units=m +no_defs +type=crs"
    );
}

#[test]
fn from_wkt1_esri() {
    let proj = proj_wkt1(
        r#"PROJCS["NAD_1983_StatePlane_California_VI_FIPS_0406_Feet",GEOGCS["GCS_North_American_1983",DATUM["D_North_American_1983",SPHEROID["GRS_1980",6378137.0,298.257222101]],PRIMEM["Greenwich",0.0],UNIT["Degree",0.0174532925199433]],PROJECTION["Lambert_Conformal_Conic"],PARAMETER["False_Easting",6561666.667],PARAMETER["False_Northing",1640416.667],PARAMETER["Central_Meridian",-116.25],PARAMETER["Standard_Parallel_1",33.8833333333333],PARAMETER["Standard_Parallel_2",32.7833333333333],PARAMETER["Latitude_Of_Origin",32.1666666666667],UNIT["US survey foot",0.304800609601219]]"#,
    );
    assert_eq!(
        proj,
        "+proj=lcc +lat_0=32.1666666666667 +lon_0=-116.25 +lat_1=33.8833333333333 +lat_2=32.7833333333333 +x_0=2000000.0001016 +y_0=500000.0001016 +datum=NAD83 +units=us-ft +no_defs +type=crs"
    );
}

#[test]
fn from_wkt1_esri_web_mercator() {
    let proj = proj_wkt1(
        r#"PROJCS["WGS_1984_Web_Mercator_Auxiliary_Sphere",GEOGCS["GCS_WGS_1984",DATUM["D_WGS_1984",SPHEROID["WGS_1984",6378137.0,298.257223563]],PRIMEM["Greenwich",0.0],UNIT["Degree",0.0174532925199433]],PROJECTION["Mercator_Auxiliary_Sphere"],PARAMETER["False_Easting",0.0],PARAMETER["False_Northing",0.0],PARAMETER["Central_Meridian",0.0],PARAMETER["Standard_Parallel_1",0.0],PARAMETER["Auxiliary_Sphere_Type",0.0],UNIT["Meter",1.0]]"#,
    );
    assert_eq!(
        proj,
        "+proj=merc +a=6378137 +b=6378137 +lat_ts=0 +lon_0=0 +x_0=0 +y_0=0 +k=1 +units=m +nadgrids=@null +wktext +no_defs +type=crs"
    );
}

/// A projected CRS named like ESRI:102113 is web mercator, whatever sphere or
/// ellipsoid its Mercator is on, as PROJ reads it.
#[test]
fn web_mercator_by_the_name_of_the_crs() {
    const WEB_MERCATOR: &str = "+proj=merc +a=6378137 +b=6378137 +lat_ts=0 +lon_0=0 +x_0=0 +y_0=0 +k=1 +units=m +nadgrids=@null +wktext +no_defs +type=crs";
    let variant_a = |longitude: f64, scale: f64| {
        format!(
            r#"METHOD["Mercator (variant A)",ID["EPSG",9804]],
                PARAMETER["Latitude of natural origin",0],
                PARAMETER["Longitude of natural origin",{longitude}],
                PARAMETER["Scale factor at natural origin",{scale}],
                PARAMETER["False easting",0],
                PARAMETER["False northing",0]"#
        )
    };
    let variant_b = r#"METHOD["Mercator (variant B)",ID["EPSG",9805]],
        PARAMETER["Latitude of 1st standard parallel",0],
        PARAMETER["Longitude of natural origin",0],
        PARAMETER["False easting",0],
        PARAMETER["False northing",0]"#;
    let wgs84 = r#"ELLIPSOID["WGS 84",6378137,298.257223563]"#;
    let sphere = r#"ELLIPSOID["Popular Visualisation Sphere",6378137,0]"#;
    let named = |name: &str, ellipsoid: &str, primem: &str, conversion: &str| {
        proj(&format!(
            r#"PROJCRS["{name}",
                BASEGEOGCRS["b",DATUM["d",{ellipsoid}]{primem}],
                CONVERSION["c",{conversion}],
                CS[Cartesian,2],AXIS["(E)",east],AXIS["(N)",north],
                LENGTHUNIT["metre",1]]"#
        ))
    };

    // ESRI:102113 as PROJ writes it in WKT2
    assert_eq!(
        named("WGS_1984_Web_Mercator", sphere, "", variant_b),
        WEB_MERCATOR
    );
    // Names are compared as PROJ compares them.
    for name in [
        "WGS_1984_Web_Mercator",
        "WGS_84_Pseudo_Mercator",
        "WGS 84 / Pseudo-Mercator",
        "wgs 1984 web mercator",
    ] {
        assert_eq!(
            named(name, wgs84, "", &variant_a(0.0, 1.0)),
            WEB_MERCATOR,
            "{name}"
        );
    }

    // Another name, and the Mercator is what it says.
    let mercator =
        "+proj=merc +lon_0=0 +k=1 +x_0=0 +y_0=0 +ellps=WGS84 +units=m +no_defs +type=crs";
    assert_eq!(
        named(
            "WGS_1984_Web_Mercator_Auxiliary_Sphere",
            wgs84,
            "",
            &variant_a(0.0, 1.0)
        ),
        mercator
    );
    // The name does not override a definition that contradicts it.
    assert_eq!(
        named("WGS_1984_Web_Mercator", wgs84, "", &variant_a(10.0, 1.0)),
        mercator.replace("+lon_0=0", "+lon_0=10")
    );
    assert_eq!(
        named("WGS_1984_Web_Mercator", wgs84, "", &variant_a(0.0, 0.9)),
        mercator.replace("+k=1", "+k=0.9")
    );
    assert_eq!(
        named(
            "WGS_1984_Web_Mercator",
            wgs84,
            r#",PRIMEM["Foo",10]"#,
            &variant_a(0.0, 1.0)
        ),
        mercator.replace("+ellps=WGS84", "+ellps=WGS84 +pm=10")
    );
    assert_eq!(
        named(
            "WGS_1984_Web_Mercator",
            r#"ELLIPSOID["a sphere",6371000,0]"#,
            "",
            &variant_a(0.0, 1.0)
        ),
        "+proj=merc +lon_0=0 +k=1 +x_0=0 +y_0=0 +R=6371000 +units=m +no_defs +type=crs"
    );
}

// ---------------------------------------------------------------------------
// Names and units that are left implicit
// ---------------------------------------------------------------------------

#[test]
fn method_and_parameters_without_identifiers() {
    // No ID anywhere and no units on the parameters: degrees, metres, and
    // unity are implied, and the names alone identify everything.
    let wkt = r#"PROJCRS["WGS 84 / UTM zone 31N",
        BASEGEOGCRS["WGS 84",DATUM["World Geodetic System 1984",
            ELLIPSOID["WGS 84",6378137,298.257223563]]],
        CONVERSION["UTM zone 31N",METHOD["Transverse Mercator"],
            PARAMETER["Latitude of natural origin",0],
            PARAMETER["Longitude of natural origin",3],
            PARAMETER["Scale factor at natural origin",0.9996],
            PARAMETER["False easting",500000],
            PARAMETER["False northing",0]],
        CS[Cartesian,2],AXIS["(E)",east],AXIS["(N)",north],LENGTHUNIT["metre",1]]"#;
    assert_eq!(
        proj(wkt),
        "+proj=utm +zone=31 +datum=WGS84 +units=m +no_defs +type=crs"
    );
}

#[test]
fn parameters_by_their_wkt1_names() {
    // WKT2 as ESRI software writes it: no ID, and the names of WKT1.
    let wkt = projected(
        r#"METHOD["Transverse_Mercator"],
            PARAMETER["False_Easting",500000],
            PARAMETER["False_Northing",0],
            PARAMETER["Central_Meridian",-123],
            PARAMETER["Scale_Factor",0.9996],
            PARAMETER["Latitude_Of_Origin",0]"#,
        EAST_NORTH,
    );
    assert_eq!(
        proj(&wkt),
        "+proj=tmerc +lat_0=0 +lon_0=-123 +k=0.9996 +x_0=500000 +y_0=0 +ellps=GRS80 +units=m +no_defs +type=crs"
    );
}

#[test]
fn identifiers_written_as_text() {
    // The codes alone say what the method and the parameters are.
    let wkt = projected(
        r#"METHOD["TM",ID["EPSG","9807"]],
            PARAMETER["lat",0,ANGLEUNIT["degree",0.0174532925199433],ID["EPSG","8801"]],
            PARAMETER["lon",9,ANGLEUNIT["degree",0.0174532925199433],ID["EPSG","8802"]],
            PARAMETER["k",0.9996,SCALEUNIT["unity",1],ID["EPSG","8805"]],
            PARAMETER["fe",1000,LENGTHUNIT["metre",1],ID["EPSG","8806"]],
            PARAMETER["fn",0,LENGTHUNIT["metre",1],ID["EPSG","8807"]]"#,
        EAST_NORTH,
    );
    assert_eq!(
        proj(&wkt),
        "+proj=tmerc +lat_0=0 +lon_0=9 +k=0.9996 +x_0=1000 +y_0=0 +ellps=GRS80 +units=m +no_defs +type=crs"
    );
}

#[test]
fn missing_parameters_take_their_defaults() {
    let wkt = projected(r#"METHOD["Transverse Mercator"]"#, EAST_NORTH);
    assert_eq!(
        proj(&wkt),
        "+proj=tmerc +lat_0=0 +lon_0=0 +k=1 +x_0=0 +y_0=0 +ellps=GRS80 +units=m +no_defs +type=crs"
    );
}

#[test]
fn parameters_are_converted_to_degrees_and_metres() {
    let wkt = projected(
        r#"METHOD["Transverse Mercator"],
            PARAMETER["Latitude of natural origin",50,ANGLEUNIT["grad",0.0157079632679489]],
            PARAMETER["Longitude of natural origin",0.5,ANGLEUNIT["radian",1]],
            PARAMETER["Scale factor at natural origin",999900,SCALEUNIT["parts per million",1E-06]],
            PARAMETER["False easting",1000,LENGTHUNIT["foot",0.3048]],
            PARAMETER["False northing",2,LENGTHUNIT["kilometre",1000]]"#,
        EAST_NORTH,
    );
    assert_eq!(
        proj(&wkt),
        "+proj=tmerc +lat_0=45 +lon_0=28.6478897565412 +k=0.9999 +x_0=304.8 +y_0=2000 +ellps=GRS80 +units=m +no_defs +type=crs"
    );
}

#[test]
fn axis_order_is_not_written() {
    let utm = r#"METHOD["Transverse Mercator"],
        PARAMETER["Latitude of natural origin",0],
        PARAMETER["Longitude of natural origin",141],
        PARAMETER["Scale factor at natural origin",0.9996],
        PARAMETER["False easting",500000],
        PARAMETER["False northing",0]"#;
    let east_north = projected(utm, EAST_NORTH);
    let north_east = projected(utm, r#"AXIS["(N)",north],AXIS["(E)",east]"#);
    assert_eq!(proj(&east_north), proj(&north_east));
}

// ---------------------------------------------------------------------------
// Datum, ellipsoid, prime meridian, and units
// ---------------------------------------------------------------------------

fn geographic(datum: &str) -> String {
    format!(
        r#"GEOGCRS["test",{datum},CS[ellipsoidal,2],
            AXIS["latitude",north],AXIS["longitude",east],
            ANGLEUNIT["degree",0.0174532925199433]]"#
    )
}

#[test]
fn datum_is_named_only_when_nothing_is_lost() {
    // The identifier is enough
    let wkt =
        geographic(r#"DATUM["NAD83",ELLIPSOID["GRS 1980",6378137,298.257222101],ID["EPSG",6269]]"#);
    assert_eq!(proj(&wkt), "+proj=longlat +datum=NAD83 +no_defs +type=crs");

    // So is the name, also for an ensemble
    let wkt = geographic(
        r#"ENSEMBLE["World Geodetic System 1984 ensemble",
            MEMBER["World Geodetic System 1984 (Transit)"],
            MEMBER["World Geodetic System 1984 (G730)"],
            ELLIPSOID["WGS 84",6378137,298.257223563],ENSEMBLEACCURACY[2]]"#,
    );
    assert_eq!(proj(&wkt), "+proj=longlat +datum=WGS84 +no_defs +type=crs");

    // Another datum on the same ellipsoid is not WGS 84
    let wkt = geographic(
        r#"DATUM["World Geodetic System 1984 (G1762)",ELLIPSOID["WGS 84",6378137,298.257223563]]"#,
    );
    assert_eq!(proj(&wkt), "+proj=longlat +ellps=WGS84 +no_defs +type=crs");

    // Nor is the right name on another ellipsoid
    let wkt = geographic(
        r#"DATUM["World Geodetic System 1984",ELLIPSOID["GRS 1980",6378137,298.257222101]]"#,
    );
    assert_eq!(proj(&wkt), "+proj=longlat +ellps=GRS80 +no_defs +type=crs");
}

#[test]
fn datum_is_known_by_its_esri_and_gdal_names() {
    let datum = |name: &str, ellipsoid: &str| {
        proj(&geographic(&format!(
            r#"DATUM["{name}",ELLIPSOID[{ellipsoid}]]"#
        )))
    };
    let wgs84 = r#""WGS 84",6378137,298.257223563"#;
    assert_eq!(
        datum("D_WGS_1984", wgs84),
        "+proj=longlat +datum=WGS84 +no_defs +type=crs"
    );
    assert_eq!(
        datum("WGS_1984", wgs84),
        "+proj=longlat +datum=WGS84 +no_defs +type=crs"
    );
    assert_eq!(
        datum(
            "D_North_American_1927",
            r#""Clarke 1866",6378206.4,294.978698213898"#
        ),
        "+proj=longlat +datum=NAD27 +no_defs +type=crs"
    );
    assert_eq!(
        datum(
            "D_North_American_1983",
            r#""GRS 1980",6378137,298.257222101"#
        ),
        "+proj=longlat +datum=NAD83 +no_defs +type=crs"
    );
    // Another datum's ESRI name on the same ellipsoid
    assert_eq!(
        datum("D_JGD_2011", r#""GRS 1980",6378137,298.257222101"#),
        "+proj=longlat +ellps=GRS80 +no_defs +type=crs"
    );
}

#[test]
fn ellipsoid_is_named_or_spelled_out() {
    let ellipsoid = |e: &str| {
        proj(&geographic(&format!(
            r#"DATUM["Some datum",ELLIPSOID[{e}]]"#
        )))
    };
    assert_eq!(
        ellipsoid(r#""Clarke 1866",6378206.4,294.978698213898"#),
        "+proj=longlat +ellps=clrk66 +no_defs +type=crs"
    );
    assert_eq!(
        ellipsoid(r#""custom",6378000,300"#),
        "+proj=longlat +a=6378000 +rf=300 +no_defs +type=crs"
    );
    assert_eq!(
        ellipsoid(r#""a sphere",6371000,0"#),
        "+proj=longlat +R=6371000 +no_defs +type=crs"
    );
    assert_eq!(
        ellipsoid(r#""the normal sphere",6370997,0"#),
        "+proj=longlat +ellps=sphere +no_defs +type=crs"
    );
    // Clarke 1880 (Benoit) in Clarke's feet
    assert_eq!(
        ellipsoid(r#""in feet",20926202,293.465,LENGTHUNIT["Clarke's foot",0.3047972654]"#),
        "+proj=longlat +a=6378249.14480801 +rf=293.465 +no_defs +type=crs"
    );
}

#[test]
fn prime_meridian_is_named_or_given_in_degrees() {
    let pm = |pm: &str| proj(&geographic(&format!("{GRS80},{pm}")));
    assert_eq!(
        pm(r#"PRIMEM["Greenwich",0]"#),
        "+proj=longlat +ellps=GRS80 +no_defs +type=crs"
    );
    assert_eq!(
        pm(r#"PRIMEM["Paris",2.5969213,ANGLEUNIT["grad",0.0157079632679489]]"#),
        "+proj=longlat +ellps=GRS80 +pm=paris +no_defs +type=crs"
    );
    assert_eq!(
        pm(r#"PRIMEM["Ferro",-17.666666667,ANGLEUNIT["degree",0.0174532925199433]]"#),
        "+proj=longlat +ellps=GRS80 +pm=ferro +no_defs +type=crs"
    );
    assert_eq!(
        pm(r#"PRIMEM["Somewhere",12.5,ANGLEUNIT["degree",0.0174532925199433]]"#),
        "+proj=longlat +ellps=GRS80 +pm=12.5 +no_defs +type=crs"
    );
    // DD.MMSSsss, as epsg.org has exported WKT2: 9°07'54.862"W and 17°40'W
    assert_eq!(
        pm(r#"PRIMEM["Lisbon",-9.0754862,ANGLEUNIT["sexagesimal DMS",0.0174532925199433]]"#),
        "+proj=longlat +ellps=GRS80 +pm=lisbon +no_defs +type=crs"
    );
    assert_eq!(
        pm(r#"PRIMEM["Ferro",-17.4,ANGLEUNIT["sexagesimal DMS",0.0174532925199433]]"#),
        "+proj=longlat +ellps=GRS80 +pm=ferro +no_defs +type=crs"
    );
}

/// A `PRIMEM` without a unit is in the angle unit written after the axes, and
/// in degrees if each axis has its own, as PROJ reads it.
#[test]
fn prime_meridian_without_a_unit() {
    let grad = r#"ANGLEUNIT["grad",0.0157079632679489]"#;
    let pm = |dimension: u8, axes: &str| {
        proj(&format!(
            r#"GEOGCRS["g",DATUM["d",ELLIPSOID["GRS 1980",6378137,298.257222101]],
                PRIMEM["Foo",10],CS[ellipsoidal,{dimension}],{axes}]"#
        ))
    };
    let latitude_longitude =
        format!(r#"AXIS["latitude",north,{grad}],AXIS["longitude",east,{grad}]"#);
    let height = r#"AXIS["ellipsoidal height (h)",up,LENGTHUNIT["metre",1]]"#;
    let in_grads = "+proj=longlat +ellps=GRS80 +pm=9 +no_defs +type=crs";
    let in_degrees = "+proj=longlat +ellps=GRS80 +pm=10 +no_defs +type=crs";

    assert_eq!(
        pm(
            2,
            &format!(r#"AXIS["latitude",north],AXIS["longitude",east],{grad}"#)
        ),
        in_grads
    );
    // The keyword that does not say what kind of unit it is
    assert_eq!(
        pm(
            2,
            r#"AXIS["latitude",north],AXIS["longitude",east],UNIT["grad",0.0157079632679489]"#
        ),
        in_grads
    );
    assert_eq!(pm(2, &latitude_longitude), in_degrees);
    assert_eq!(pm(3, &format!("{latitude_longitude},{height}")), in_degrees);
    assert_eq!(pm(3, &format!("{height},{latitude_longitude}")), in_degrees);
}

#[test]
fn linear_unit_is_named_or_given_in_metres() {
    let unit = |unit: &str| {
        proj(&projected_with(
            GRS80,
            r#"METHOD["Equal Earth",ID["EPSG",1078]]"#,
            EAST_NORTH,
            unit,
        ))
    };
    let expected = |unit: &str| {
        format!("+proj=eqearth +lon_0=0 +x_0=0 +y_0=0 +ellps=GRS80 {unit} +no_defs +type=crs")
    };
    assert_eq!(unit(r#"LENGTHUNIT["metre",1]"#), expected("+units=m"));
    assert_eq!(unit(r#"LENGTHUNIT["foot",0.3048]"#), expected("+units=ft"));
    assert_eq!(
        unit(r#"LENGTHUNIT["US survey foot",0.304800609601219]"#),
        expected("+units=us-ft")
    );
    assert_eq!(
        unit(r#"LENGTHUNIT["kilometre",1000]"#),
        expected("+units=km")
    );
    assert_eq!(
        unit(r#"LENGTHUNIT["German legal metre",1.0000135965]"#),
        expected("+to_meter=1.0000135965")
    );
}

#[test]
fn vertical_unit_of_a_compound_crs() {
    let compound = |unit: &str| {
        proj(&format!(
            r#"COMPOUNDCRS["test",
                GEOGCRS["WGS 84",DATUM["World Geodetic System 1984",
                    ELLIPSOID["WGS 84",6378137,298.257223563]],
                    CS[ellipsoidal,2],AXIS["latitude",north],AXIS["longitude",east],
                    ANGLEUNIT["degree",0.0174532925199433]],
                VERTCRS["height",VDATUM["Some vertical datum"],
                    CS[vertical,1],AXIS["gravity-related height (H)",up],{unit}]]"#
        ))
    };
    assert_eq!(
        compound(r#"LENGTHUNIT["metre",1]"#),
        "+proj=longlat +datum=WGS84 +vunits=m +no_defs +type=crs"
    );
    assert_eq!(
        compound(r#"LENGTHUNIT["foot",0.3048]"#),
        "+proj=longlat +datum=WGS84 +vunits=ft +no_defs +type=crs"
    );
    assert_eq!(
        compound(r#"LENGTHUNIT["Clarke's foot",0.3047972654]"#),
        "+proj=longlat +datum=WGS84 +vto_meter=0.3047972654 +no_defs +type=crs"
    );
}

// ---------------------------------------------------------------------------
// Projections with rules of their own
// ---------------------------------------------------------------------------

const KROVAK_PARAMETERS: &str = r#"
    PARAMETER["Latitude of projection centre",49.5,ID["EPSG",8811]],
    PARAMETER["Longitude of origin",24.8333333333333,ID["EPSG",8833]],
    PARAMETER["Co-latitude of cone axis",30.2881397527778,ID["EPSG",1036]],
    PARAMETER["Latitude of pseudo standard parallel",78.5,ID["EPSG",8818]],
    PARAMETER["Scale factor on pseudo standard parallel",0.9999,ID["EPSG",8819]],
    PARAMETER["False easting",0,ID["EPSG",8806]],
    PARAMETER["False northing",0,ID["EPSG",8807]]"#;

#[test]
fn krovak_axes() {
    let krovak = |axes: &str| {
        proj(&projected(
            &format!(r#"METHOD["Krovak",ID["EPSG",9819]],{KROVAK_PARAMETERS}"#),
            axes,
        ))
    };
    let rest = "+lat_0=49.5 +lon_0=24.8333333333333 +alpha=30.2881397527778 +k=0.9999 +x_0=0 +y_0=0 +ellps=GRS80 +units=m +no_defs +type=crs";
    assert_eq!(
        krovak(r#"AXIS["southing (X)",south],AXIS["westing (Y)",west]"#),
        format!("+proj=krovak +axis=swu {rest}")
    );
    assert_eq!(
        krovak(r#"AXIS["westing (Y)",west],AXIS["southing (X)",south]"#),
        format!("+proj=krovak +czech {rest}")
    );
}

#[test]
fn krovak_north_orientated_needs_the_built_in_angles() {
    let wkt = projected(
        &format!(r#"METHOD["Krovak (North Orientated)",ID["EPSG",1041]],{KROVAK_PARAMETERS}"#),
        EAST_NORTH,
    );
    assert!(proj(&wkt).starts_with("+proj=krovak +lat_0=49.5 "));

    let wkt = wkt.replace("78.5", "78");
    assert_eq!(
        proj_error(&wkt),
        ProjStringError::UnsupportedParameterValue {
            method: "Krovak (North Orientated)".to_string(),
            name: "Latitude of pseudo standard parallel".to_string(),
            value: 78.0,
        }
    );
}

#[test]
fn transverse_mercator_south_orientated_has_no_false_origin() {
    let tmso = |easting: f64| {
        projected(
            &format!(
                r#"METHOD["Transverse Mercator (South Orientated)",ID["EPSG",9808]],
                PARAMETER["Latitude of natural origin",0,ID["EPSG",8801]],
                PARAMETER["Longitude of natural origin",29,ID["EPSG",8802]],
                PARAMETER["Scale factor at natural origin",1,ID["EPSG",8805]],
                PARAMETER["False easting",{easting},ID["EPSG",8806]],
                PARAMETER["False northing",0,ID["EPSG",8807]]"#
            ),
            r#"AXIS["westing (Y)",west],AXIS["southing (X)",south]"#,
        )
    };
    assert_eq!(
        proj(&tmso(0.0)),
        "+proj=tmerc +axis=wsu +lat_0=0 +lon_0=29 +k=1 +x_0=0 +y_0=0 +ellps=GRS80 +units=m +no_defs +type=crs"
    );
    assert_eq!(
        proj_error(&tmso(500000.0)),
        ProjStringError::UnsupportedParameterValue {
            method: "Transverse Mercator (South Orientated)".to_string(),
            name: "False easting".to_string(),
            value: 500000.0,
        }
    );
}

#[test]
fn hotine_oblique_mercator_without_rectified_grid_angle() {
    // PROJ takes a missing +gamma for +alpha, so it must not be written as 0.
    let wkt = projected(
        r#"METHOD["Hotine Oblique Mercator (variant B)",ID["EPSG",9815]],
            PARAMETER["Latitude of projection centre",4,ID["EPSG",8811]],
            PARAMETER["Longitude of projection centre",115,ID["EPSG",8812]],
            PARAMETER["Azimuth at projection centre",53.3158204722222,ID["EPSG",8813]],
            PARAMETER["Scale factor at projection centre",0.99984,ID["EPSG",8815]],
            PARAMETER["Easting at projection centre",590476.87,ID["EPSG",8816]],
            PARAMETER["Northing at projection centre",442857.65,ID["EPSG",8817]]"#,
        EAST_NORTH,
    );
    assert_eq!(
        proj(&wkt),
        "+proj=omerc +lat_0=4 +lonc=115 +alpha=53.3158204722222 +k=0.99984 +x_0=590476.87 +y_0=442857.65 +ellps=GRS80 +units=m +no_defs +type=crs"
    );
}

#[test]
fn mercator_variant_a_needs_the_equator() {
    let wkt = projected(
        r#"METHOD["Mercator (variant A)",ID["EPSG",9804]],
            PARAMETER["Latitude of natural origin",10,ID["EPSG",8801]],
            PARAMETER["Longitude of natural origin",110,ID["EPSG",8802]],
            PARAMETER["Scale factor at natural origin",0.997,ID["EPSG",8805]],
            PARAMETER["False easting",3900000,ID["EPSG",8806]],
            PARAMETER["False northing",900000,ID["EPSG",8807]]"#,
        EAST_NORTH,
    );
    assert_eq!(
        proj_error(&wkt),
        ProjStringError::UnsupportedParameterValue {
            method: "Mercator (variant A)".to_string(),
            name: "Latitude of natural origin".to_string(),
            value: 10.0,
        }
    );
    assert_eq!(
        proj(&wkt.replace(r#"origin",10,"#, r#"origin",0,"#)),
        "+proj=merc +lon_0=110 +k=0.997 +x_0=3900000 +y_0=900000 +ellps=GRS80 +units=m +no_defs +type=crs"
    );
}

#[test]
fn spherical_formulas_are_not_forced_on_a_sphere() {
    let laea = |ellipsoid: &str| {
        proj(&projected_with(
            &format!(r#"DATUM["Some datum",ELLIPSOID[{ellipsoid}]]"#),
            r#"METHOD["Lambert Azimuthal Equal Area (Spherical)",ID["EPSG",1027]]"#,
            EAST_NORTH,
            METRE,
        ))
    };
    assert_eq!(
        laea(r#""WGS 84",6378137,298.257223563"#),
        "+proj=laea +R_A +lat_0=0 +lon_0=0 +x_0=0 +y_0=0 +ellps=WGS84 +units=m +no_defs +type=crs"
    );
    assert_eq!(
        laea(r#""a sphere",6371007,0"#),
        "+proj=laea +lat_0=0 +lon_0=0 +x_0=0 +y_0=0 +R=6371007 +units=m +no_defs +type=crs"
    );
}

#[test]
fn projections_that_only_proj_has() {
    // A method without an EPSG code, found by name
    let wkt = projected(
        r#"METHOD["Mollweide"],PARAMETER["Longitude of natural origin",10],
            PARAMETER["False easting",0],PARAMETER["False northing",0]"#,
        EAST_NORTH,
    );
    assert_eq!(
        proj(&wkt),
        "+proj=moll +lon_0=10 +x_0=0 +y_0=0 +ellps=GRS80 +units=m +no_defs +type=crs"
    );

    // PROJ's own way of naming a projection it has no WKT2 method for
    let wkt = projected(
        r#"METHOD["PROJ ob_tran o_proj=moll"],
            PARAMETER["o_lat_p",45,ANGLEUNIT["degree",0.0174532925199433]],
            PARAMETER["o_lon_p",-90,ANGLEUNIT["degree",0.0174532925199433]],
            PARAMETER["lon_0",0,ANGLEUNIT["degree",0.0174532925199433]]"#,
        EAST_NORTH,
    );
    assert_eq!(
        proj(&wkt),
        "+proj=ob_tran +o_proj=moll +o_lat_p=45 +o_lon_p=-90 +lon_0=0 +ellps=GRS80 +units=m +no_defs +type=crs"
    );

    // The same in grads, under the keyword that does not say what kind of
    // unit it is
    let wkt = wkt.replace(
        r#"45,ANGLEUNIT["degree",0.0174532925199433]"#,
        r#"50,UNIT["grad",0.015707963267949]"#,
    );
    assert_eq!(
        proj(&wkt),
        "+proj=ob_tran +o_proj=moll +o_lat_p=45 +o_lon_p=-90 +lon_0=0 +ellps=GRS80 +units=m +no_defs +type=crs"
    );
}

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[test]
fn unknown_method() {
    let wkt = projected(r#"METHOD["My own projection"]"#, EAST_NORTH);
    assert_eq!(
        proj_error(&wkt),
        ProjStringError::UnsupportedMethod {
            name: "My own projection".to_string()
        }
    );
}

#[test]
fn vertical_crs_alone() {
    let wkt = r#"VERTCRS["height",VDATUM["Some vertical datum"],
        CS[vertical,1],AXIS["gravity-related height (H)",up],LENGTHUNIT["metre",1]]"#;
    let error = proj_error(wkt);
    assert!(matches!(error, ProjStringError::UnsupportedCrs { .. }));
    assert_eq!(
        error.to_string(),
        "a vertical CRS on its own cannot be written as a PROJ string"
    );
}

#[test]
fn geocentric_crs_must_be_in_metres() {
    let geocentric = |unit: &str| {
        format!(
            r#"GEODCRS["test",{GRS80},
                CS[Cartesian,3],AXIS["(X)",geocentricX],AXIS["(Y)",geocentricY],
                AXIS["(Z)",geocentricZ],{unit}]"#
        )
    };
    assert_eq!(
        proj(&geocentric(r#"LENGTHUNIT["metre",1]"#)),
        "+proj=geocent +ellps=GRS80 +units=m +no_defs +type=crs"
    );
    assert_eq!(
        proj_error(&geocentric(r#"LENGTHUNIT["kilometre",1000]"#)),
        ProjStringError::UnsupportedUnit {
            name: "kilometre".to_string()
        }
    );
}

#[test]
fn every_crs_type_has_the_method() {
    let Crs::ProjectedCrs(projected) =
        parse_wkt2(&projected(r#"METHOD["Mollweide"]"#, EAST_NORTH)).unwrap()
    else {
        panic!("expected ProjectedCrs");
    };
    assert!(
        projected
            .to_proj_string()
            .unwrap()
            .starts_with("+proj=moll ")
    );

    let Crs::GeogCrs(geographic) = parse_wkt2(&geographic(GRS80)).unwrap() else {
        panic!("expected GeogCrs");
    };
    assert_eq!(
        geographic.to_proj_string().unwrap(),
        "+proj=longlat +ellps=GRS80 +no_defs +type=crs"
    );
}

// ---------------------------------------------------------------------------
// With a datum shift
// ---------------------------------------------------------------------------

/// What PROJ 9.8.1 writes for a `BOUNDCRS` with the same parameters.
#[test]
#[cfg(feature = "definitions")]
fn towgs84() {
    let tokyo = [-146.414, 507.337, 680.507, 0.0, 0.0, 0.0, 0.0];
    let cuba = [2.478, 149.752, 197.726, 0.526, 0.498, -0.501, 0.685];
    let zeros = [0.0; 7];
    #[rustfmt::skip]
    let expected: &[(i32, [f64; 7], &str)] = &[
        (30169, tokyo, "+proj=tmerc +lat_0=36 +lon_0=139.833333333334 +k=0.9999 +x_0=0 +y_0=0 +ellps=bessel +towgs84=-146.414,507.337,680.507,0,0,0,0 +units=m +no_defs +type=crs"),
        // `+datum=` gives way to the ellipsoid.
        (4267, cuba, "+proj=longlat +ellps=clrk66 +towgs84=2.478,149.752,197.726,0.526,0.498,-0.501,0.685 +no_defs +type=crs"),
        (4326, zeros, "+proj=longlat +ellps=WGS84 +towgs84=0,0,0,0,0,0,0 +no_defs +type=crs"),
        (4978, zeros, "+proj=geocent +ellps=WGS84 +towgs84=0,0,0,0,0,0,0 +units=m +no_defs +type=crs"),
        (6677, zeros, "+proj=tmerc +lat_0=36 +lon_0=139.833333333334 +k=0.9999 +x_0=0 +y_0=0 +ellps=GRS80 +towgs84=0,0,0,0,0,0,0 +units=m +no_defs +type=crs"),
        (27561, cuba, "+proj=lcc +lat_1=49.5 +lat_0=49.5 +lon_0=0 +k_0=0.999877341 +x_0=600000 +y_0=200000 +ellps=clrk80ign +pm=paris +towgs84=2.478,149.752,197.726,0.526,0.498,-0.501,0.685 +units=m +no_defs +type=crs"),
        // NAD27 + NGVD29 height (ftUS)
        (7406, cuba, "+proj=longlat +ellps=clrk66 +towgs84=2.478,149.752,197.726,0.526,0.498,-0.501,0.685 +vunits=us-ft +no_defs +type=crs"),
    ];
    for (code, towgs84, expected) in expected {
        let crs = parse_wkt2(&crate::epsg_to_wkt2(*code).unwrap()).unwrap();
        assert_eq!(
            crs.to_proj_string_with_towgs84(*towgs84).as_deref(),
            Ok(*expected),
            "EPSG:{code}"
        );
    }
}

/// PROJ drops the shift without an error.
#[test]
#[cfg(feature = "definitions")]
fn towgs84_of_web_mercator() {
    let crs = parse_wkt2(&crate::epsg_to_wkt2(3857).unwrap()).unwrap();
    assert_eq!(
        crs.to_proj_string_with_towgs84([0.0; 7]),
        crs.to_proj_string()
    );
    let shift = [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.1];
    assert!(matches!(
        crs.to_proj_string_with_towgs84(shift),
        Err(ProjStringError::UnsupportedCrs { .. })
    ));
}
