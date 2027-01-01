//! Reprojection between two CRSs, as an application does it: epsg-utils writes the
//! PROJ strings and proj4rs transforms, and PROJ does the same with EPSG codes.

use epsg_utils::{Crs, shifts_to_wgs84};
use proj_tests::{Point, Proj, distance, distance_on_earth, epsg, proj4rs_transform};

/// The PROJ string of a CRS with one of its shifts.
fn string_with_shift(crs: &Crs, code: i32) -> String {
    let shifts = shifts_to_wgs84(crs);
    let shift = shifts.iter().find(|shift| shift.code == code);
    let shift = shift.unwrap_or_else(|| panic!("{code} is not a shift of {:?}", crs.to_epsg()));
    crs.to_proj_string_with_towgs84(shift.towgs84).unwrap()
}

/// The whole way from a CRS to web mercator and back. PROJ chooses the shift
/// itself, by the area and the accuracy. The code is the one of its choice.
#[test]
fn to_web_mercator_and_back() {
    #[rustfmt::skip]
    let cases: &[(i32, i32, Point)] = &[
        (30169, 15484, (139.767, 35.68)), // Tokyo / Japan Plane Rectangular CS IX
        (2451, 1826, (139.767, 35.68)),   // JGD2000 / Japan Plane Rectangular CS IX
        (6677, 9936, (139.767, 35.68)),   // JGD2011 / Japan Plane Rectangular CS IX
        (5179, 15831, (127.0, 37.5)),     // KGD2002 / Unified CS
        (27700, 1314, (-0.12, 51.5)),     // OSGB36 / British National Grid
        (29902, 1641, (-6.3, 53.3)),      // TM65 / Irish Grid
        (28992, 4833, (5.0, 52.3)),       // Amersfoort / RD New
        (31370, 15929, (4.35, 50.85)),    // BD72 / Belgian Lambert 72
        (21781, 1766, (7.45, 46.95)),     // CH1903 / LV03
        (2056, 1676, (7.45, 46.95)),      // CH1903+ / LV95
        (5514, 5239, (14.4, 50.1)),       // S-JTSK / Krovak East North
        (31467, 1777, (9.0, 48.8)),       // DHDN / 3-degree Gauss-Kruger zone 3
        (31256, 1618, (16.37, 48.2)),     // MGI / Austria GK East
        (3003, 1660, (9.19, 45.46)),      // Monte Mario / Italy zone 1
        (2100, 1272, (23.7, 38.0)),       // GGRS87 / Greek Grid
        (28404, 5044, (20.5, 52.0)),      // Pulkovo 1942 / Gauss-Kruger zone 4
        (23030, 1633, (-3.7, 40.4)),      // ED50 / UTM zone 30N
        (24378, 1156, (74.3, 31.5)),      // Kalianpur 1975 / India zone I
        (26915, 1188, (-93.0, 45.0)),     // NAD83 / UTM zone 15N
        (26715, 1175, (-93.0, 45.0)),     // NAD27 / UTM zone 15N
        (4267, 1175, (-93.0, 45.0)),      // NAD27
        (29101, 5882, (-47.9, -15.8)),    // SAD69 / Brazil Polyconic
        (20255, 1666, (145.0, -37.8)),    // AGD66 / AMG zone 55
        (28355, 1150, (145.0, -37.8)),    // GDA94 / MGA zone 55
        (27200, 1564, (174.8, -41.3)),    // NZGD49 / New Zealand Map Grid
        // Not on Greenwich
        (27572, 1193, (2.35, 48.85)),     // NTF (Paris) / Lambert zone II
        (21780, 1766, (7.45, 46.95)),     // CH1903 (Bern) / LV03C
        (31288, 1618, (13.0, 47.5)),      // MGI (Ferro) / Austria zone M28
        (5221, 5239, (14.4, 50.1)),       // S-JTSK (Ferro) / Krovak East North
        (5330, 8452, (107.6, -6.9)),      // Batavia (Jakarta) / NEIEZ
        (27393, 1654, (10.75, 59.9)),     // NGO 1948 (Oslo) / NGO zone III
        (20790, 1988, (-9.14, 38.7)),     // Lisbon (Lisbon) / Portuguese National Grid
        (29701, 6873, (47.5, -18.9)),     // Tananarive (Paris) / Laborde Grid
        (4802, 1125, (-74.1, 4.6)),       // Bogota 1975 (Bogota)
        // In Sardinia, because PROJ applies no shift to it on the mainland
        (4806, 1169, (9.1, 39.2)),        // Monte Mario (Rome)
        (4904, 1990, (-9.14, 38.7)),      // Lisbon 1890 (Lisbon)
    ];
    let proj = Proj::new();
    let web_mercator = epsg(3857).to_proj_string().unwrap();
    for &(code, shift_code, place) in cases {
        let crs = epsg(code);
        let from_wgs84 = proj.transformation("EPSG:4326", &format!("EPSG:{code}"));
        let point = from_wgs84.unwrap().forward(place).unwrap();
        let transformation = proj
            .transformation(&format!("EPSG:{code}"), "EPSG:3857")
            .unwrap();
        let expected = transformation.forward(point).unwrap();
        let expected_back = transformation.inverse(expected).unwrap();

        let string = string_with_shift(&crs, shift_code);

        let actual = proj4rs_transform(&string, &web_mercator, point).unwrap();
        let error = distance(actual, expected);
        assert!(error < 1e-5, "EPSG:{code}: {error} m off");

        let back = proj4rs_transform(&web_mercator, &string, expected).unwrap();
        let error = match crs {
            Crs::GeogCrs(_) => distance_on_earth(back, expected_back),
            _ => distance(back, expected_back),
        };
        assert!(error < 1e-5, "EPSG:{code}: {error} m off on the way back");
    }
}

/// What the caller gets by leaving the shift out: an error at best.
#[test]
fn without_a_shift() {
    let proj = Proj::new();
    let place = (139.76704, 35.67997);
    let transformation = proj.transformation("EPSG:4301", "EPSG:4326").unwrap();
    let expected = transformation.forward(place).unwrap();
    let wgs84 = epsg(4326).to_proj_string().unwrap();
    let error =
        |tokyo: &str| distance_on_earth(proj4rs_transform(tokyo, &wgs84, place).unwrap(), expected);

    let tokyo = epsg(4301);
    assert!(error(&string_with_shift(&tokyo, 15484)) < 1e-6);
    let off = error(&tokyo.to_proj_string().unwrap());
    assert!((400.0..500.0).contains(&off), "{off} m");

    // proj4rs takes `+datum=NAD27` to mean grid files.
    let nad27 = epsg(4267).to_proj_string().unwrap();
    assert!(proj4rs_transform(&nad27, &wgs84, (-93.0, 45.0)).is_err());
}
