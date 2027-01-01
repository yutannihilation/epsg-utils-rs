//! Tests for the lookup of datum shifts.
//!
//! The parameters, areas, and accuracies are those of the EPSG Dataset v13.113.
//! All of the table was compared with PROJ 9.9.1 when it was generated: each
//! shift in a PROJ string moves coordinates as the EPSG transformation does.

use super::*;
use crate::{epsg_to_projjson, epsg_to_wkt2, parse_projjson, parse_wkt1, parse_wkt2};

fn shifts(code: i32) -> Vec<DatumShift> {
    shifts_to_wgs84(&parse_wkt2(&epsg_to_wkt2(code).unwrap()).unwrap())
}

fn shift(crs: i32, code: i32) -> DatumShift {
    let shifts = shifts(crs);
    let found = shifts.iter().find(|shift| shift.code == code);
    found.expect("the shift is a candidate").clone()
}

#[test]
fn nad27() {
    assert_eq!(shifts(4267).len(), 30);
    assert_eq!(
        shift(4267, 1175),
        DatumShift {
            code: 1175,
            name: "NAD27 to WGS 84 (6)".to_string(),
            towgs84: [-8.0, 159.0, 175.0, 0.0, 0.0, 0.0, 0.0],
            accuracy: Some(7.0),
            area_name: "USA - CONUS west of Mississippi River - onshore".to_string(),
            west: -124.79,
            south: 25.83,
            east: -89.64,
            north: 49.05,
        }
    );
    let alaska = shift(4267, 1176);
    assert_eq!(alaska.towgs84, [-5.0, 135.0, 172.0, 0.0, 0.0, 0.0, 0.0]);
    assert_eq!(alaska.accuracy, Some(12.0));
}

#[test]
fn candidates_per_datum() {
    for (crs, count) in [
        (4230, 33), // ED50
        (4301, 6),  // Tokyo
        (30169, 6), // Tokyo, by way of the base CRS
        (4139, 1),  // Puerto Rico
        (4490, 0),  // China 2000
        (4275, 1),  // NTF
        (7789, 0),  // ITRF2014, geocentric
        (5705, 0),  // a vertical CRS
    ] {
        assert_eq!(shifts(crs).len(), count, "EPSG:{crs}");
    }
    let tokyo = shift(30169, 15484);
    assert_eq!(
        tokyo.towgs84,
        [-146.414, 507.337, 680.507, 0.0, 0.0, 0.0, 0.0]
    );
    assert_eq!(tokyo.accuracy, Some(9.0));
    let puerto_rico = shift(4139, 1893);
    assert_eq!(
        puerto_rico.towgs84,
        [11.0, 72.0, -101.0, 0.0, 0.0, 0.0, 0.0]
    );
    assert_eq!(puerto_rico.accuracy, Some(6.0));
}

/// They have the shifts of the same datum on Greenwich.
#[test]
fn datum_on_another_meridian() {
    // NTF (Paris), and NTF (Paris) / Lambert zone II
    assert_eq!(shifts(4807), shifts(4275));
    assert_eq!(shifts(27572), shifts(4275));
    let crs = parse_wkt2(&epsg_to_wkt2(27572).unwrap()).unwrap();
    assert_eq!(
        crs.to_proj_string_with_towgs84(shift(27572, 1193).towgs84)
            .unwrap(),
        "+proj=lcc +lat_1=46.8 +lat_0=46.8 +lon_0=0 +k_0=0.99987742 +x_0=600000 +y_0=2200000 \
         +ellps=clrk80ign +pm=paris +towgs84=-168,-60,320,0,0,0,0 +units=m +no_defs +type=crs"
    );
    // MGI (Ferro) has the ones of MGI, and not of MGI 1901.
    assert_eq!(shifts(4805), shifts(4312));
}

/// EPSG names these datums like the ones on Greenwich, with the meridian in
/// parentheses. If this fails after an update of the dataset, look for a longitude
/// rotation (method 9601) between the two datums, and correct `ON_GREENWICH`.
#[test]
fn on_greenwich_is_complete() {
    // Voirol 1879 (Paris), for which EPSG has no transformation
    const UNRELATED: i32 = 6821;

    let expected: Vec<(i32, i32)> = (1024..=32767)
        .filter_map(|code| {
            let datum = definitions::datum(code)?;
            let (name, _) = datum.name.rsplit_once(" (")?;
            let greenwich = definitions::datum_code(name)?;
            let is_pair = code != UNRELATED
                && datum.meridian_degrees != 0.0
                && definitions::datum(greenwich)?.meridian_degrees == 0.0;
            is_pair.then_some((code, greenwich))
        })
        .collect();
    assert_eq!(ON_GREENWICH[..], expected);

    // None has a shift of its own, which would be left out.
    for (datum, _) in ON_GREENWICH {
        assert!(TABLE.iter().all(|(code, _)| *code != datum), "{datum}");
    }
}

#[test]
fn compound_crs_has_the_shifts_of_its_horizontal_component() {
    // NAD27 + NGVD29 height (ftUS)
    assert_eq!(shifts(7406), shifts(4267));
}

/// Coordinate Frame rotations turn the other way than `+towgs84`.
#[test]
fn coordinate_frame_rotation() {
    assert_eq!(
        shift(4267, 15978).towgs84,
        [2.478, 149.752, 197.726, 0.526, 0.498, -0.501, 0.685]
    );
}

#[test]
fn position_vector_keeps_its_signs() {
    // WGS 72 to WGS 84 (1)
    assert_eq!(
        shift(4322, 1237).towgs84,
        [0.0, 0.0, 4.5, 0.0, 0.0, 0.554, 0.2263]
    );
}

#[test]
fn other_units() {
    let assert_close = |crs, code, expected: [f64; 7]| {
        let actual = shift(crs, code).towgs84;
        for (a, b) in actual.iter().zip(expected) {
            assert!((a - b).abs() < 1e-6, "{code}: {actual:?}");
        }
    };
    // Amersfoort to WGS 84 (1): Position Vector, microradians
    let amersfoort = [
        593.16, 26.15, 478.54, -1.304398, -0.103297, -1.144501, 4.0775,
    ];
    assert_close(4289, 1112, amersfoort);
    // CH1903 to WGS 84 (1): Coordinate Frame, centesimal seconds
    let ch1903 = [
        660.077, 13.551, 369.344, -0.804816, -0.577692, -0.952236, 5.66,
    ];
    assert_close(4149, 1753, ch1903);
    // GDA94 to WGS 84 (2): millimetres, milliarc-seconds, parts per billion
    let gda94 = [
        0.06155, -0.01087, -0.04019, 0.0394924, 0.0327221, 0.0328979, -0.009994,
    ];
    assert_close(4283, 9688, gda94);
}

#[test]
fn molodensky_badekas_is_left_out() {
    // Korean 1985 and Macao 1920 have no other transformation.
    assert_eq!(shifts(4162), []);
    assert_eq!(shifts(8428), []);
    // Katanga 1955 has another one.
    let katanga: Vec<i32> = shifts(4695).iter().map(|shift| shift.code).collect();
    assert_eq!(katanga, [4066]);
}

#[test]
fn wgs84_has_a_zero_shift() {
    // Geographic, projected, and geocentric
    for crs in [4326, 32631, 3857, 4978] {
        let shifts = shifts(crs);
        assert_eq!(shifts.len(), 1, "EPSG:{crs}");
        assert_eq!(shifts[0].code, 0);
        assert_eq!(shifts[0].towgs84, [0.0; 7]);
    }
}

/// Coordinate Frame between geocentric CRSs. ONGD17 has no other.
#[test]
fn transformation_to_geocentric_wgs84() {
    assert_eq!(shifts(9294).len(), 1);
    assert_eq!(
        shift(9294, 9298).towgs84,
        [
            1.16835, -1.42001, -2.24431, -0.00822, -0.05508, 0.01818, 0.23388
        ]
    );
}

const CLARKE_1866: &str = "6378206.4,294.978698213898";
const WGS84_ELLIPSOID: &str = "6378137,298.257223563";

/// The shifts of a CRS with this datum name, ellipsoid, and identifier.
fn shifts_of(datum: &str, ellipsoid: &str, id: &str) -> Vec<DatumShift> {
    let wkt = format!(
        r#"GEOGCRS["any",DATUM["{datum}",ELLIPSOID["any",{ellipsoid}]],
            CS[ellipsoidal,2],AXIS["latitude",north],AXIS["longitude",east],
            ANGLEUNIT["degree",0.0174532925199433]{id}]"#
    );
    shifts_to_wgs84(&parse_wkt2(&wkt).unwrap())
}

#[test]
fn datum_by_its_name() {
    for name in [
        "North American Datum 1927",
        "North_American_Datum_1927",
        "D_North_American_1927",
    ] {
        assert_eq!(shifts_of(name, CLARKE_1866, ""), shifts(4267), "{name}");
    }
    for name in ["World Geodetic System 1984", "WGS_1984"] {
        assert_eq!(shifts_of(name, WGS84_ELLIPSOID, ""), shifts(4326), "{name}");
    }
    for name in ["unknown", "Not specified (based on Clarke 1866)"] {
        assert_eq!(shifts_of(name, CLARKE_1866, ""), [], "{name}");
    }
}

/// PROJ writes the code of the CRS but not of the datum, and its name can be
/// one that EPSG has changed since. JGD2011 is on "Japanese Geodetic Datum 2024"
/// now.
#[test]
fn datum_by_the_code_of_the_crs() {
    const GRS80: &str = "6378137,298.257222101";
    let old_name = "Japanese Geodetic Datum 2011";
    let jgd2011 = shifts(6668);
    assert_eq!(jgd2011.len(), 1);
    assert_eq!(shifts_of(old_name, GRS80, r#",ID["EPSG",6668]"#), jgd2011);

    // EPSG:6677, with an identifier on the base CRS, the CRS itself, or both
    let projected = |base_id: &str, id: &str| {
        format!(
            r#"PROJCRS["any",BASEGEOGCRS["JGD2011",
                DATUM["{old_name}",ELLIPSOID["GRS 1980",{GRS80}]]{base_id}],
                CONVERSION["any",METHOD["Transverse Mercator",ID["EPSG",9807]]],
                CS[Cartesian,2],AXIS["(X)",north],AXIS["(Y)",east],
                LENGTHUNIT["metre",1]{id}]"#
        )
    };
    let shifts_of_wkt = |wkt: &str| shifts_to_wgs84(&parse_wkt2(wkt).unwrap());
    let (base_id, id) = (r#",ID["EPSG",6668]"#, r#",ID["EPSG",6677]"#);
    assert_eq!(shifts_of_wkt(&projected(base_id, id)), jgd2011);
    assert_eq!(shifts_of_wkt(&projected(base_id, "")), jgd2011);
    assert_eq!(shifts_of_wkt(&projected("", id)), jgd2011);

    // JGD2011 / Japan Plane Rectangular CS IX + JGD2011 (vertical) height
    let compound = |id: &str| {
        format!(
            r#"COMPOUNDCRS["any",{},VERTCRS["any",VDATUM["any"],CS[vertical,1],
                AXIS["height",up],LENGTHUNIT["metre",1]]{id}]"#,
            projected("", "")
        )
    };
    assert_eq!(shifts_of_wkt(&compound("")), []);
    assert_eq!(shifts_of_wkt(&compound(r#",ID["EPSG",6697]"#)), jgd2011);
}

/// Whatever the name or the code says, a datum on another ellipsoid is not that
/// datum.
#[test]
fn another_ellipsoid() {
    const SPHERE: &str = "6371229,0";
    assert_eq!(shifts_of("World Geodetic System 1984", SPHERE, ""), []);
    assert_eq!(
        shifts_of("World Geodetic System 1984", SPHERE, r#",ID["EPSG",4326]"#),
        []
    );
    // The WKT1 parser gives the datum its code by the name alone.
    let crs = parse_wkt1(
        r#"GEOGCS["any",DATUM["WGS_1984",SPHEROID["Sphere",6371229,0]],
            PRIMEM["Greenwich",0],UNIT["degree",0.0174532925199433]]"#,
    );
    assert_eq!(shifts_to_wgs84(&crs.unwrap()), []);

    // Rounded, as in many files
    let rounded = "6378206.4,294.979";
    let nad27 = shifts_of("North American Datum 1927", rounded, "");
    assert_eq!(nad27.len(), 30);
}

/// As ESRI writes it, without any code
#[test]
fn from_wkt1() {
    for (datum, spheroid, code) in [
        ("D_Tokyo", r#""Bessel_1841",6377397.155,299.1528128"#, 4301),
        // ESRI also gives these names to a deprecated datum.
        (
            "D_South_American_1969",
            r#""GRS_1967_Truncated",6378160.0,298.25"#,
            4618,
        ),
        (
            "D_Kerguelen_Island_1949",
            r#""International_1924",6378388.0,297.0"#,
            4698,
        ),
        // The name of the datum that EPSG replaced by an ensemble
        (
            "D_Greenland_1996",
            r#""GRS_1980",6378137.0,298.257222101"#,
            4747,
        ),
    ] {
        let crs = parse_wkt1(&format!(
            r#"GEOGCS["any",DATUM["{datum}",SPHEROID[{spheroid}]],
                PRIMEM["Greenwich",0.0],UNIT["Degree",0.0174532925199433]]"#
        ));
        let found = shifts_to_wgs84(&crs.unwrap());
        assert!(!found.is_empty(), "{datum}");
        assert_eq!(found, shifts(code), "{datum}");
    }
}

/// PROJ writes PROJJSON without the identifier of the datum.
#[test]
fn from_projjson_of_proj() {
    let projjson = epsg_to_projjson(30169).unwrap();
    let mut projjson: serde_json::Value = serde_json::from_str(&projjson).unwrap();
    let datum = projjson["base_crs"]["datum"].as_object_mut().unwrap();
    assert!(datum.remove("id").is_some());

    let crs = parse_projjson(&projjson.to_string()).unwrap();
    let crs = Crs::ProjectedCrs(Box::new(crs));
    assert_eq!(shifts_to_wgs84(&crs), shifts(4301));
}

/// A GeoTIFF may give the datum code only (Old Hawaiian, 6135).
#[test]
fn from_geokeys_with_a_datum_code() {
    #[rustfmt::skip]
    let directory = [
        1, 1, 0, 7,
        1024, 0, 1, 2,         // GTModelType: geographic
        2048, 0, 1, 32767,     // GeographicType: user-defined
        2050, 0, 1, 6135,      // GeogGeodeticDatum
        2054, 0, 1, 9102,      // GeogAngularUnits: degree
        2056, 0, 1, 7008,      // GeogEllipsoid: Clarke 1866
        2057, 34736, 1, 0,     // GeogSemiMajorAxis
        2058, 34736, 1, 1,     // GeogSemiMinorAxis
    ];
    let crs = crate::parse_geokeys(&directory, &[6378206.4, 6356583.8], "").unwrap();
    let shifts = shifts_to_wgs84(&crs);
    assert_eq!(shifts.len(), 5);
    let oahu = shifts.iter().find(|shift| shift.code == 15828).unwrap();
    assert_eq!(oahu.towgs84, [58.0, -283.0, -182.0, 0.0, 0.0, 0.0, 0.0]);
    assert_eq!(oahu.accuracy, Some(14.0));
}

#[test]
fn table_is_sound() {
    let shifts = &*TABLE;
    assert_eq!(shifts.len(), 833);
    assert!(shifts.is_sorted_by_key(|(datum, shift)| (*datum, shift.code)));
    for (datum, shift) in shifts {
        assert!(definitions::datum(*datum).is_some(), "datum {datum}");
        assert_ne!(*datum, WGS84);
        assert!(shift.south <= shift.north, "{}", shift.code);
        for longitude in [shift.west, shift.east] {
            assert!((-180.0..=180.0).contains(&longitude), "{}", shift.code);
        }
    }
}
