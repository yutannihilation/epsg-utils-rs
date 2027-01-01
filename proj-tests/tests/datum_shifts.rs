//! Reprojection from every datum to WGS 84: proj4rs with the `+towgs84` of this
//! crate, and PROJ with the EPSG transformation of the same code.

use std::collections::BTreeSet;

use epsg_utils::{Crs, shifts_to_wgs84};
use proj_tests::{Area, Point, Proj, all_epsg, distance_on_earth, proj4rs_transform};

const WGS84: &str = "+proj=longlat +ellps=WGS84 +towgs84=0,0,0,0,0,0,0 +no_defs";

/// The transformations that EPSG defines between geocentric CRSs, with the code of
/// the source CRS.
const GEOCENTRIC: [(i32, i32); 3] = [(7377, 7371), (9298, 9292), (10834, 10829)];

/// From longitude and latitude on a datum to WGS 84, by an EPSG transformation.
/// `None` if PROJ does not know it.
fn transform_with_proj(proj: &Proj, crs: i32, shift: i32, points: &[Point]) -> Option<Vec<Point>> {
    let operation = proj.epsg_operation(shift)?;
    let geocentric = GEOCENTRIC.iter().find(|(code, _)| *code == shift);
    let Some((_, geocentric)) = geocentric else {
        return Some(
            points
                .iter()
                .map(|p| operation.forward(*p).unwrap())
                .collect(),
        );
    };
    let to_geocentric = proj
        .transformation(&format!("EPSG:{crs}"), &format!("EPSG:{geocentric}"))
        .unwrap();
    let from_geocentric = proj.transformation("EPSG:4978", "EPSG:4326").unwrap();
    let transform = |&(x, y): &Point| {
        let point = to_geocentric.forward_3d([x, y, 0.0])?;
        let [x, y, _] = from_geocentric.forward_3d(operation.forward_3d(point)?)?;
        Some((x, y))
    };
    Some(points.iter().map(|p| transform(p).unwrap()).collect())
}

#[test]
fn every_shift_agrees_with_proj() {
    let proj = Proj::new();
    // Several CRSs can be on the same datum.
    let mut seen = BTreeSet::new();
    let mut compared = 0;
    let mut different = Vec::new();

    for (code, crs) in all_epsg() {
        if !matches!(crs, Crs::GeogCrs(_)) {
            continue;
        }
        for shift in shifts_to_wgs84(&crs) {
            // 0 is the one of WGS 84 itself.
            if shift.code == 0 || !seen.insert(shift.code) {
                continue;
            }
            let area = Area {
                west: shift.west,
                south: shift.south,
                east: shift.east,
                north: shift.north,
            };
            let points = area.points();
            let Some(expected) = transform_with_proj(&proj, code, shift.code, &points) else {
                continue;
            };
            compared += 1;

            let source = crs.to_proj_string_with_towgs84(shift.towgs84).unwrap();
            for (point, expected) in points.into_iter().zip(expected) {
                let actual = proj4rs_transform(&source, WGS84, point).unwrap();
                let error = distance_on_earth(actual, expected);
                if error.is_nan() || error > 1e-6 {
                    different.push(format!(
                        "{} ({}) at {point:?}: {error} m off\n  {source}",
                        shift.name, shift.code
                    ));
                }
            }
        }
    }
    assert!(compared > 800, "only {compared} compared");
    assert!(different.is_empty(), "{}", different.join("\n"));
}
