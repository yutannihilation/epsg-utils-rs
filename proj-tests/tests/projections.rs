//! Reprojection from longitude and latitude to every projected CRS, on the same
//! datum: proj4rs with the PROJ strings of this crate, and PROJ with the EPSG codes.

use std::collections::BTreeMap;

use epsg_utils::Crs;
use epsg_utils::crs::AuthorityId;
use proj_tests::{Proj, all_epsg, distance, epsg, proj4rs_transform};

/// Where proj4rs 0.3.1 does not give what PROJ gives. If one of these starts to
/// agree, remove it here.
///
/// - 4087: `+proj=eqc` is always spherical in proj4rs. PROJ has the ellipsoidal
///   formula.
/// - 5224, 5225, 5515, 5516: proj4rs has no `+proj=mod_krovak`.
/// - 9311: with a `+towgs84`, proj4rs takes the sphere of `+R_A` to be the
///   ellipsoid of the datum, which moves the latitude.
const DIFFERENT: [i32; 6] = [4087, 5224, 5225, 5515, 5516, 9311];

/// Cassini-Soldner with axes to the south and the west. PROJ strings have no axes
/// for it, so proj4rs gives easting, northing.
const SOUTH_WEST: [i32; 2] = [8044, 8045];

#[test]
fn every_projection_agrees_with_proj() {
    let proj = Proj::new();
    let mut compared = 0;
    let mut different = BTreeMap::new();

    for (code, crs) in all_epsg() {
        let Crs::ProjectedCrs(projected) = &crs else {
            continue;
        };
        // Some methods have no PROJ string, and PROJ does not know the newest codes.
        let Ok(target) = crs.to_proj_string_with_towgs84([0.0; 7]) else {
            continue;
        };
        let Some(target_crs) = proj.epsg_crs(code) else {
            continue;
        };
        compared += 1;

        // The CRS that it is based on. As a string, it is in degrees in PROJ too. The
        // points count from Greenwich.
        let base = &projected.base_geodetic_crs.identifiers[0].authority_unique_id;
        let AuthorityId::Number(base) = base else {
            panic!("{base:?} is not an EPSG code");
        };
        let source = epsg(*base as i32)
            .to_proj_string_with_towgs84([0.0; 7])
            .unwrap();
        let without = |string: &str, key: &str| {
            let parameters = string.split(' ').filter(|p| !p.starts_with(key));
            parameters.collect::<Vec<_>>().join(" ")
        };
        let source = without(&source, "+pm=");
        // This has no `+datum=`, for which PROJ would search its database for shifts.
        let source_of_proj = without(&source, "+towgs84=");
        let transformation = proj
            .transformation(&source_of_proj, &format!("EPSG:{code}"))
            .unwrap();

        for point in target_crs.area().unwrap().points() {
            let mut expected = transformation.forward(point).unwrap();
            if SOUTH_WEST.contains(&code) {
                expected = (-expected.1, -expected.0);
            }
            let actual = proj4rs_transform(&source, &target, point);
            if !matches!(actual, Ok(actual) if distance(actual, expected) < 1e-6) {
                different.insert(
                    code,
                    format!("EPSG:{code} at {point:?}: {actual:?}, PROJ: {expected:?}\n  {target}"),
                );
            }
        }
    }

    assert!(compared > 5300, "only {compared} compared");
    assert!(
        different.keys().eq(&DIFFERENT),
        "expected only {DIFFERENT:?} to be different\n{}",
        different.into_values().collect::<Vec<_>>().join("\n")
    );
}
