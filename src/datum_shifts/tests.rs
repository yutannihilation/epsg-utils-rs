//! Tests for the lookup of datum shifts.
//!
//! The parameters, areas, and accuracies are those of the EPSG Dataset v13.108.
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
        (4807, 0),  // NTF (Paris), which only has the one of NTF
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

/// The pivot point of Molodensky-Badekas is folded into the translation.
#[test]
fn molodensky_badekas() {
    // Korean 1985 to WGS 84 (1). By EPSG, the pivot point itself is only
    // translated.
    const PIVOT: [f64; 3] = [-3159521.31, 4068151.32, 3748113.85];
    let [dx, dy, dz, rx, ry, rz, ds] = shift(4162, 5191).towgs84;
    assert_eq!([rx, ry, rz, ds], [1.162, -2.347, -1.592, 6.342]);

    let [x, y, z] = PIVOT;
    let [rx, ry, rz] = [rx, ry, rz].map(|r| (r / 3600.0).to_radians());
    let scale = 1.0 + ds * 1e-6;
    let moved = [
        dx + scale * (x - rz * y + ry * z) - x,
        dy + scale * (rz * x + y - rx * z) - y,
        dz + scale * (-ry * x + rx * y + z) - z,
    ];
    for (moved, translation) in moved.iter().zip([-145.907, 505.034, 685.756]) {
        assert!((moved - translation).abs() < 1e-5, "{moved}");
    }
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

/// The CRS code is not needed, and neither is the datum's if its name is known.
#[test]
fn datum_without_a_code() {
    let crs = |datum: &str| {
        let ellipsoid = r#"ELLIPSOID["any",6378206.4,294.978698213898]"#;
        let wkt = format!(
            r#"GEOGCRS["any",DATUM[{datum},{ellipsoid}],
                CS[ellipsoidal,2],AXIS["latitude",north],AXIS["longitude",east],
                ANGLEUNIT["degree",0.0174532925199433]]"#
        );
        shifts_to_wgs84(&parse_wkt2(&wkt).unwrap())
    };
    let nad27 = shifts(4267);
    assert_eq!(crs(r#""North American Datum 1927""#), nad27);
    assert_eq!(crs(r#""North_American_Datum_1927""#), nad27);
    assert_eq!(crs(r#""D_North_American_1927""#), nad27);
    assert_eq!(crs(r#""World Geodetic System 1984""#), shifts(4326));
    assert_eq!(crs(r#""WGS_1984""#), shifts(4326));
    assert_eq!(crs(r#""unknown""#), []);
    assert_eq!(crs(r#""Not specified (based on Clarke 1866)""#), []);
}

#[test]
fn from_wkt1() {
    let crs = parse_wkt1(
        r#"GEOGCS["GCS_Tokyo",DATUM["D_Tokyo",SPHEROID["Bessel_1841",6377397.155,299.1528128]],
            PRIMEM["Greenwich",0.0],UNIT["Degree",0.0174532925199433]]"#,
    );
    assert_eq!(shifts_to_wgs84(&crs.unwrap()), shifts(4301));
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
    let shifts = TABLE.shifts();
    assert_eq!(shifts.len(), 839);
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
